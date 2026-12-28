// The colour stripe in the knob of a fader: what it shows by itself, what
// the operator connected to it instead, and the colour it gets from the
// values the server reports (US-600, US-601; ADR-0120).
import { targetsText } from "./effects";
import type { Control } from "../protocol/Control";
import type { FixtureState } from "../protocol/FixtureState";
import type { Indicator } from "../protocol/Indicator";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import type { ValuesQuery } from "../protocol/ValuesQuery";
import type { ValuesReport } from "../protocol/ValuesReport";
import { behaviourOf } from "./controls";
import { COLOUR_CHANNEL, COLOUR_PARTS, hasGroupColour } from "./groupcolour";
import { colourOf, targetsOf } from "./pages";
import { fixtureLight } from "./stageplan";
import { buildTree, type TreeNode } from "./targetpicker";

function members(show: State, group: string): number[] {
  return show.groups.find((g) => g.name === group)?.fixtures ?? [];
}

function ownerOf(show: State, universe: number, channel: number): FixtureState | undefined {
  return show.fixtures.find(
    (f) =>
      f.universe === universe && channel >= f.address && channel < f.address + f.channels.length,
  );
}

function groupChannel(show: State, group: string, name: string) {
  return show.group_channels?.find((g) => g.group === group)?.channels.find((c) => c.name === name);
}

/** The fixtures one target of a fader reaches. */
function reached(target: Link, show: State, selection: number[]): number[] {
  switch (target.type) {
    case "Group":
      return members(show, target.name);
    case "Fixture":
      return [target.fixture];
    case "GroupChannel": {
      const channel = groupChannel(show, target.group, target.channel);
      if (!channel || target.channel === COLOUR_CHANNEL) return members(show, target.group);
      return channel.routes.filter((r) => r.attribute !== null).map((r) => r.fixture);
    }
    case "Channel": {
      const owner = ownerOf(show, target.universe, target.channel);
      return owner ? [owner.id] : [];
    }
    case "Attribute":
    case "Palette":
      return target.group === undefined ? selection : members(show, target.group);
    case "Scene": {
      const scene = show.scenes.find((s) => s.name === target.name);
      return [...(scene?.values ?? []), ...(scene?.colours ?? [])].map((v) => v.fixture);
    }
    case "Effect": {
      const instance = show.effects?.instances?.find((i) => i.name === target.name);
      if (!instance) return [];
      return (instance.targets ?? []).flatMap((t) =>
        t.type === "Fixture" ? [t.fixture] : members(show, t.group),
      );
    }
    default:
      return [];
  }
}

/** Whether what an indicator names is still there; "Off" names nothing. */
function exists(indicator: Indicator, show: State): boolean {
  switch (indicator.type) {
    case "Off":
    case "FirstFixture":
      return true;
    case "GroupColour":
      return hasGroupColour(show, indicator.group);
    case "Fixture":
      return show.fixtures.some((f) => f.id === indicator.fixture);
    case "Channel":
      return ownerOf(show, indicator.universe, indicator.channel) !== undefined;
    case "GroupChannel":
      return groupChannel(show, indicator.group, indicator.channel) !== undefined;
    case "Output": {
      const instance = show.effects?.instances?.find((i) => i.name === indicator.instance);
      const definition = show.effects?.definitions?.find((d) => d.name === instance?.definition);
      return definition?.outputs.some((o) => o.name === indicator.output) ?? false;
    }
  }
}

/** Whether a control has a stripe in its cap: a fader that is no crossfader. */
const striped = (control: Control) =>
  control.kind === "Fader" && targetsOf(control)[0]?.type !== "Crossfader";

/**
 * The source the cap of a fader shows: the indicator chosen, where the light
 * of the first fixture stands for the first fixture, in patch order, of its
 * first target that reaches one; nothing while it is Automatic or without a
 * stripe.
 */
// @req FR-904, FR-905, FR-1468
function sourceOf(control: Control, show: State, selection: number[]): Indicator | undefined {
  const chosen = control.indicator;
  if (!striped(control) || !chosen || chosen.type === "Off") return undefined;
  if (chosen.type !== "FirstFixture") return exists(chosen, show) ? chosen : undefined;
  const behaviour = behaviourOf(control);
  if (behaviour === "Speed" || behaviour === "Size") return undefined;
  for (const target of targetsOf(control)) {
    const ids = new Set(reached(target, show, selection));
    const [first] = show.fixtures
      .filter((f) => ids.has(f.id))
      .sort((a, b) => a.universe - b.universe || a.address - b.address);
    if (first) return { type: "Fixture", fixture: first.id };
  }
  return undefined;
}

/** What the server has to report for the knob of this control. */
export function stripeQuery(
  control: Control,
  show: State,
  selection: number[],
): Required<Omit<ValuesQuery, "sources">> {
  const query: Required<Omit<ValuesQuery, "sources">> = {
    fixtures: [],
    channels: [],
    group_channels: [],
    outputs: [],
  };
  const source = sourceOf(control, show, selection);
  switch (source?.type) {
    case "Fixture":
      query.fixtures = [source.fixture];
      break;
    case "GroupColour":
      query.fixtures = members(show, source.group);
      break;
    case "Channel":
      query.channels = [{ universe: source.universe, channel: source.channel }];
      break;
    case "GroupChannel":
      query.group_channels = [{ group: source.group, channel: source.channel }];
      break;
    case "Output":
      query.outputs = [{ instance: source.instance, output: source.output }];
      break;
  }
  return query;
}

function css(red: number, green: number, blue: number): string {
  return `rgb(${Math.round(red)}, ${Math.round(green)}, ${Math.round(blue)})`;
}

const white = (level: number) => css(level, level, level);

/**
 * The colour of the stripe in the knob of this control, or undefined for a
 * knob without one. Automatic shows the colour of the track. A group colour, a group channel and an effect output are
 * values before the masters, so the grand master and blackout darken them
 * here (Q-522).
 */
// @req FR-900, FR-904, FR-1462
export function knobStripe(
  control: Control,
  show: State,
  selection: number[],
  report: ValuesReport | undefined,
): string | undefined {
  const chosen = control.indicator;
  const automatic = !chosen || (chosen.type !== "Off" && !exists(chosen, show));
  if (automatic) return striped(control) ? colourOf(control) : undefined;
  const source = sourceOf(control, show, selection);
  if (!source || !report) return undefined;
  const master = show.blackout ? 0 : (show.grand_master ?? 100) / 100;
  switch (source.type) {
    case "Fixture": {
      const fixture = show.fixtures.find((f) => f.id === source.fixture);
      const values = report.fixtures.find((f) => f.fixture === source.fixture)?.output;
      if (!fixture || !values) return undefined;
      const { colour, intensity } = fixtureLight(show, fixture, values);
      const part = (at: number) => parseInt(colour.slice(at, at + 2), 16) * intensity;
      return css(part(1), part(3), part(5));
    }
    case "GroupColour": {
      const values = members(show, source.group).flatMap((id) => {
        const fixture = show.fixtures.find((f) => f.id === id);
        const before = report.fixtures.find((f) => f.fixture === id)?.before;
        return fixture && before ? [{ fixture, before }] : [];
      });
      if (values.length === 0) return undefined;
      const [red, green, blue] = COLOUR_PARTS.map(([attribute]) => {
        const sum = values.reduce(
          (total, v) => total + (v.before[v.fixture.channels.indexOf(attribute)] ?? 0),
          0,
        );
        return (sum / values.length) * master;
      });
      return css(red ?? 0, green ?? 0, blue ?? 0);
    }
    case "Channel": {
      const found = report.channels.find(
        (c) => c.universe === source.universe && c.channel === source.channel,
      );
      return found && white(found.output);
    }
    case "GroupChannel": {
      const found = report.group_channels.find(
        (c) => c.group === source.group && c.channel === source.channel,
      );
      return found && white(found.before * master);
    }
    case "Output": {
      const found = report.outputs.find(
        (o) => o.instance === source.instance && o.output === source.output,
      );
      return found && white((found.level / 100) * 255 * master);
    }
    default:
      return undefined;
  }
}

/** A node of the indicator picker; one without an indicator only opens. */
export interface IndicatorNode {
  key: string;
  label: string;
  detail: string;
  indicator?: Indicator;
  children: IndicatorNode[];
}

export interface IndicatorSection {
  title: string;
  nodes: IndicatorNode[];
}

function indicatorNode(show: State, node: TreeNode): IndicatorNode {
  const link = node.link;
  let indicator: Indicator | undefined;
  if (link.type === "Fixture") indicator = { type: "Fixture", fixture: link.fixture };
  else if (link.type === "Channel")
    indicator = { type: "Channel", universe: link.universe, channel: link.channel };
  else if (link.type === "GroupChannel")
    indicator =
      link.channel === COLOUR_CHANNEL && hasGroupColour(show, link.group)
        ? { type: "GroupColour", group: link.group }
        : { type: "GroupChannel", group: link.group, channel: link.channel };
  return {
    key: node.key,
    label: node.label,
    detail: node.detail,
    ...(indicator ? { indicator } : {}),
    children: node.children.map((child) => indicatorNode(show, child)),
  };
}

/** The tree of the target picker with the effect instances and their outputs. */
// @req FR-904
export function indicatorTree(show: State): IndicatorSection[] {
  const sections: IndicatorSection[] = buildTree(show, true).map((s) => ({
    title: s.title,
    nodes: s.nodes.map((n) => indicatorNode(show, n)),
  }));
  const effects = (show.effects?.instances ?? []).map((i): IndicatorNode => {
    const definition = show.effects?.definitions?.find((d) => d.name === i.definition);
    return {
      key: `effect:${i.name}`,
      label: i.name,
      detail: `${i.definition} · ${targetsText(show, i)}`,
      children: (definition?.outputs ?? []).map((o) => ({
        key: `output:${i.name}/${o.name}`,
        label: `${i.name} · ${o.name}`,
        detail: "effect output",
        indicator: { type: "Output", instance: i.name, output: o.name },
        children: [],
      })),
    };
  });
  if (effects.length > 0) sections.push({ title: "Effects", nodes: effects });
  return sections;
}

/** The nodes that contain `query` (case ignored) and everything above them. */
export function searchIndicators(sections: IndicatorSection[], query: string): IndicatorSection[] {
  const q = query.trim().toLowerCase();
  const filter = (nodes: IndicatorNode[]): IndicatorNode[] =>
    nodes.flatMap((n) => {
      const children = filter(n.children);
      const hit = `${n.label} ${n.detail}`.toLowerCase().includes(q);
      return hit || children.length > 0 ? [{ ...n, children }] : [];
    });
  if (q === "") return sections;
  return sections.map((s) => ({ ...s, nodes: filter(s.nodes) })).filter((s) => s.nodes.length > 0);
}

/** The name of an indicator as the properties show it. */
export function indicatorText(indicator: Indicator | undefined, show: State): string {
  if (!indicator || !exists(indicator, show)) return "Automatic";
  switch (indicator.type) {
    case "Off":
      return "None";
    case "FirstFixture":
      return "Light of the first fixture";
    case "GroupColour":
      return `${indicator.group} · ${COLOUR_CHANNEL}`;
    case "Fixture":
      return show.fixtures.find((f) => f.id === indicator.fixture)?.name ?? "Automatic";
    case "Channel": {
      const tree = indicatorTree(show);
      const key = `channel:${indicator.universe}.${indicator.channel}`;
      const find = (nodes: IndicatorNode[]): string | undefined => {
        for (const n of nodes) {
          const label = n.key === key ? n.label : find(n.children);
          if (label !== undefined) return label;
        }
        return undefined;
      };
      return find(tree.flatMap((s) => s.nodes)) ?? key;
    }
    case "GroupChannel": {
      const channel = groupChannel(show, indicator.group, indicator.channel);
      return `${indicator.group} · ${channel?.label ?? indicator.channel}`;
    }
    case "Output":
      return `${indicator.instance} · ${indicator.output}`;
  }
}
