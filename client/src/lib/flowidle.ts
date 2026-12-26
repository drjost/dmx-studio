// The inputs connected to a fixture channel and the channels connected to a
// control, for the Signal flow view (FR-715, FR-716, Q-456). The engine
// reports the sources that send; this module finds everything that is
// connected in the show and keeps it in one stable order.
import type { Attribute } from "../protocol/Attribute";
import type { Control } from "../protocol/Control";
import type { EffectInstance } from "../protocol/EffectInstance";
import type { EffectTarget } from "../protocol/EffectTarget";
import type { FixtureFlow } from "../protocol/FixtureFlow";
import type { FixtureState } from "../protocol/FixtureState";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowSource } from "../protocol/FlowSource";
import type { State } from "../protocol/State";
import {
  CHANNEL_VALUE,
  channelFaders,
  channelInputName,
  channelSourceName,
  isChannelRemote,
} from "./channelvalue";
import { flowSourceChips, SOURCE_COLOURS, type SourceChip } from "./flowboard";
import { reaches } from "./linking";
import { fedInstances, groupChannelLabel } from "./mixing";
import { targetsOf } from "./pages";
import { pageNames } from "./placements";

/** The kinds of input, in the order they are listed. */
// @req FR-815, FR-839: effect instances follow the group channels; those that act
// after the mix come last.
const RANK = {
  hand: 0,
  scene: 1,
  control: 2,
  channelValue: 3,
  groupChannel: 4,
  effect: 5,
  afterMix: 6,
} as const;

/** One input connected to a channel, whether it sends or not. */
interface Input {
  rank: number;
  /** The name it is ordered by within its kind. */
  name: string;
  label: string;
  via: string;
  colour: string;
  sends: (source: FlowSource) => boolean;
  /** Whether it acts through this source without giving a value itself. */
  acts?: (source: FlowSource) => boolean;
}

function input(
  rank: number,
  name: string,
  label: string,
  colour: string,
  sends: Input["sends"],
  more: Partial<Input> = {},
): Input {
  return { rank, name, label, via: "", colour, sends, ...more };
}

/** "→ group › channel" by the name the group channel is shown by (FR-714). */
function viaText(show: State, group: string, channel: string): string {
  return `→ ${group} · ${groupChannelLabel(show, group, channel)}`;
}

/** The route of the group channel `channel` of `group` to `fixture`, if any. */
function routed(show: State, group: string, channel: string, fixture: number): Attribute | null {
  const state = show.group_channels
    ?.find((g) => g.group === group)
    ?.channels.find((c) => c.name === channel);
  return state?.routes.find((r) => r.fixture === fixture)?.attribute ?? null;
}

const members = (show: State, group: string) =>
  show.groups.find((g) => g.name === group)?.fixtures ?? [];

const allControls = (show: State) =>
  show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls);

/** The channels of each fixture a control is connected to. */
function controlChannels(show: State, control: Control, fixture: FixtureState): Attribute[] {
  const found = (
    reaches(control, show, []).find((r) => r.fixture.id === fixture.id)?.channels ?? []
  )
    // By address: a raw channel is named by its fixture, not its attribute.
    .flatMap((c) => fixture.channels[c.address - fixture.address] ?? []);
  return [...new Set(found)];
}

/** Where a control sends through a group channel to the channel, if it does. */
function controlVia(show: State, control: Control, fixture: number, attribute: Attribute): string {
  const link = targetsOf(control).find(
    (t) =>
      t.type === "GroupChannel" &&
      // @req FR-726: the group channel "Colour" stands for red, green and blue.
      routed(show, t.group, t.channel === "Colour" ? attribute : t.channel, fixture) === attribute,
  );
  return link?.type === "GroupChannel" ? viaText(show, link.group, link.channel) : "";
}

/** A control's name, followed by the pages of a linked one. */
// @req FR-720
const withPages = (show: State, name: string) =>
  [name, ...pageNames(show.layouts, name)].join(" · ");

const byName = (kind: FlowSource["kind"], name: string) => (s: FlowSource) =>
  s.kind === kind && s.name === name;

/** The channel of `fixture` an output of an instance on `group` drives, as the engine routes it. */
// @req FR-815
function effectChannel(
  show: State,
  group: string,
  target: EffectTarget,
  fixture: FixtureState,
): Attribute | null {
  if (!members(show, group).includes(fixture.id)) return null;
  if (target.to === "Channel") return routed(show, group, target.channel, fixture.id);
  // An attribute goes through the group channel of that attribute, if the group has one.
  const channel = show.group_channels
    ?.find((g) => g.group === group)
    ?.channels.find((c) => c.attribute === target.attribute);
  if (channel) return channel.routes.find((r) => r.fixture === fixture.id)?.attribute ?? null;
  return fixture.channels.includes(target.attribute) ? target.attribute : null;
}

/** The channels of `fixture` that the outputs of `instance` drive. */
// @req FR-815, FR-840
function instanceChannels(
  show: State,
  instance: EffectInstance,
  fixture: FixtureState,
): Attribute[] {
  return Object.values(instance.outputs ?? {}).flatMap((target) => {
    const found = target ? effectChannel(show, instance.group, target, fixture) : null;
    return found === null ? [] : [found];
  });
}

/** Whether the instance reads the value before it, so that it acts after the mix. */
// @req FR-839
function actsAfterMix(show: State, instance: EffectInstance): boolean {
  return (show.effects?.definitions ?? []).some(
    (d) => d.name === instance.definition && d.inputs.some((i) => i.builtin === "Before"),
  );
}

/** The effect instances whose outputs drive the channel, running or not. */
// @req FR-815, FR-839
function effectInputs(show: State, fixture: FixtureState, attribute: Attribute): Input[] {
  return (show.effects?.instances ?? [])
    .filter((instance) => drives(show, instance, fixture, attribute))
    .map((instance) =>
      input(
        actsAfterMix(show, instance) ? RANK.afterMix : RANK.effect,
        instance.name,
        instance.name,
        SOURCE_COLOURS.effect,
        byName("Effect", instance.name),
      ),
    );
}

/** Whether an output of the instance drives the channel. */
const drives = (
  show: State,
  instance: EffectInstance,
  fixture: FixtureState,
  attribute: Attribute,
) => instanceChannels(show, instance, fixture).includes(attribute);

/**
 * The controls that are connected to the channel only by feeding an input of an
 * instance that drives it, leaving out those already `listed`.
 */
// @req FR-840, FR-846
function feeding(
  show: State,
  fixture: FixtureState,
  attribute: Attribute,
  listed: Input[],
): Input[] {
  const names = new Set(listed.filter((i) => i.rank === RANK.control).map((i) => i.name));
  return allControls(show).flatMap((control): Input[] => {
    if (names.has(control.name)) return [];
    const fed = fedInstances(show, control.name).filter((i) => drives(show, i, fixture, attribute));
    if (fed.length === 0) return [];
    names.add(control.name);
    return [
      input(
        RANK.control,
        control.name,
        withPages(show, control.name),
        SOURCE_COLOURS.control,
        byName("Control", control.name),
        { acts: (s) => s.kind === "Effect" && fed.some((i) => i.name === s.name) },
      ),
    ];
  });
}

/** Every input the show connects to the channel. */
function connected(show: State, fixture: FixtureState, attribute: Attribute): Input[] {
  const inputs: Input[] = [
    input(RANK.hand, "", "Set by hand", SOURCE_COLOURS.hand, (s) => s.kind === "ByHand"),
  ];
  for (const scene of show.scenes) {
    if (!scene.values.some((v) => v.fixture === fixture.id && v.attribute === attribute)) continue;
    inputs.push(
      input(
        RANK.scene,
        scene.name,
        `Scene ${scene.name}`,
        SOURCE_COLOURS.scene,
        (s) => (s.kind === "Scene" || s.kind === "Fader") && s.name === scene.name,
      ),
    );
  }
  for (const control of allControls(show)) {
    if (isChannelRemote(control)) continue;
    if (inputs.some((i) => i.rank === RANK.control && i.name === control.name)) continue;
    if (!controlChannels(show, control, fixture).includes(attribute)) continue;
    inputs.push(
      input(
        RANK.control,
        control.name,
        withPages(show, control.name),
        SOURCE_COLOURS.control,
        byName("Control", control.name),
        { via: controlVia(show, control, fixture.id, attribute) },
      ),
    );
  }
  inputs.push(...feeding(show, fixture, attribute, inputs));
  // @req FR-723, FR-839: one input for the channel value faders that reach the channel.
  const faders = channelFaders(show).filter((c) =>
    controlChannels(show, c, fixture).includes(attribute),
  );
  if (faders.length > 0) {
    inputs.push(
      input(
        RANK.channelValue,
        CHANNEL_VALUE,
        channelInputName(faders),
        SOURCE_COLOURS.control,
        byName("Control", CHANNEL_VALUE),
      ),
    );
  }
  for (const group of show.group_channels ?? []) {
    for (const channel of group.channels) {
      if (routed(show, group.group, channel.name, fixture.id) !== attribute) continue;
      const label = `Group channel ${group.group} · ${groupChannelLabel(channel)}`;
      inputs.push(
        input(
          RANK.groupChannel,
          label,
          label,
          SOURCE_COLOURS.groupChannel,
          (s) => s.group === group.group && s.channel === channel.name,
        ),
      );
    }
  }
  return [...inputs, ...effectInputs(show, fixture, attribute)];
}

/** An input for a sending source that nothing connected in the show names. */
function reported(source: FlowSource): Input {
  const rank =
    source.kind === "ByHand" || source.kind === "Programmer"
      ? RANK.hand
      : source.kind === "Scene" || source.kind === "Fader"
        ? RANK.scene
        : source.kind === "Effect"
          ? RANK.effect
          : RANK.control;
  return input(rank, source.name, source.name, "", byName(source.kind, source.name));
}

/** A sending source as it is named: with its faders or its pages. */
// @req FR-720, FR-723
function sourceName(show: State, channel: FlowChannel, source: FlowSource): string {
  return source.name === CHANNEL_VALUE
    ? channelSourceName(show, channel, source)
    : withPages(show, source.name);
}

/** The chip of a source that sends, worded as the report has it. */
function sending(show: State, channel: FlowChannel, source: FlowSource): SourceChip {
  const [chip] = flowSourceChips({ ...channel, sources: [source] }, null, (s) =>
    sourceName(show, channel, s),
  );
  const via = source.group && source.channel ? viaText(show, source.group, source.channel) : "";
  return { ...(chip as SourceChip), via };
}

/** The chip of an input that gives no value: idle, or listed under another. */
function silent(i: Input, acting: boolean): SourceChip {
  return {
    name: i.label,
    via: i.via,
    colour: i.colour,
    level: 0,
    winner: false,
    ...(acting ? { noValue: true } : { idle: true }),
  };
}

/**
 * The chips of `channel` of the fixture: every connected input, by kind and
 * then by name, whether it sends or not. The order does not depend on what
 * sends.
 */
// @req FR-715
export function inputChips(show: State, fixture: number, channel: FlowChannel): SourceChip[] {
  const state = show.fixtures.find((f) => f.id === fixture);
  if (!state) return channel.sources.map((s) => sending(show, channel, s));
  const inputs = connected(show, state, channel.attribute);
  for (const source of channel.sources) {
    const known = inputs.some((i) => i.rank !== RANK.groupChannel && i.sends(source));
    if (!known) inputs.push(reported(source));
  }
  inputs.sort((a, b) => a.rank - b.rank || a.name.localeCompare(b.name));
  // A source is listed once; a group channel sums up what passes through it.
  const listed = new Set<FlowSource>();
  return inputs.flatMap((i): SourceChip[] => {
    const own = channel.sources.filter((s) => i.sends(s));
    // @req FR-839
    const place = i.rank === RANK.afterMix ? { afterMix: true } : {};
    if (i.rank === RANK.groupChannel) {
      const through = own.find((s) => s.counts) ?? own.at(-1);
      if (!through) return [silent(i, false)];
      const chip = sending(show, channel, through);
      return [{ ...chip, name: i.label, via: "", colour: i.colour }];
    }
    const fresh = own.filter((s) => !listed.has(s));
    fresh.forEach((s) => listed.add(s));
    if (fresh.length > 0) return fresh.map((s) => ({ ...sending(show, channel, s), ...place }));
    const acting = own.length > 0 || channel.sources.some((s) => i.acts?.(s));
    return [{ ...silent(i, acting), ...place }];
  });
}

/** A row of the view By control. */
export interface ControlRow {
  fixture: number;
  /** The name of the fixture. */
  name: string;
  channel: FlowChannel;
  chips: SourceChip[];
  /** Whether the control or instance sends nothing to the channel now. */
  idle: boolean;
}

/**
 * The channels the control or effect instance `source` is
 * connected to, in patch order and then channel order, with what it sends
 * there. `flows` are the reports of the fixtures; `kind` tells a control and
 * an instance of the same name apart.
 */
// @req FR-716, FR-840
export function controlRows(
  show: State,
  flows: FixtureFlow[],
  source: string,
  kind: "control" | "effect" = "control",
): ControlRow[] {
  const isEffect = kind === "effect";
  const controls = isEffect
    ? []
    : source === CHANNEL_VALUE
      ? channelFaders(show)
      : allControls(show).filter((c) => c.name === source);
  // A control that starts an instance or feeds its input sends through it.
  const started = controls.flatMap((c) => targetsOf(c));
  const effects = new Set(
    isEffect
      ? [source]
      : [
          ...started.flatMap((t) => (t.type === "Effect" ? [t.name] : [])),
          ...controls.flatMap((c) => fedInstances(show, c.name).map((i) => i.name)),
        ],
  );
  const others = new Set(isEffect ? [] : [source]);
  const names = [...new Set([...others, ...effects])];
  const instances = (show.effects?.instances ?? []).filter((i) => effects.has(i.name));
  // A scene or an instance may have the same name; their sources are not meant.
  const meant = (s: FlowSource) =>
    s.kind === "Effect" ? effects.has(s.name) : s.kind !== "Scene" && others.has(s.name);
  // The sort is stable: the channels of a fixture keep their order.
  const patched = [...show.fixtures].sort(
    (a, b) => a.universe - b.universe || a.address - b.address || a.id - b.id,
  );
  return patched.flatMap((fixture): ControlRow[] => {
    const flow = flows.find((f) => f.fixture === fixture.id);
    if (!flow) return [];
    const linked = new Set([
      ...controls.flatMap((c) => controlChannels(show, c, fixture)),
      ...instances.flatMap((i) => instanceChannels(show, i, fixture)),
    ]);
    return flow.channels.flatMap((channel): ControlRow[] => {
      const sent = names.flatMap((n) =>
        flowSourceChips(
          { ...channel, sources: channel.sources.filter((s) => s.name !== n || meant(s)) },
          n,
          (s) => sourceName(show, channel, s),
        ),
      );
      if (sent.length === 0 && !linked.has(channel.attribute)) return [];
      const via = controls
        .map((c) => controlVia(show, c, fixture.id, channel.attribute))
        .find((v) => v !== "");
      const quiet: SourceChip = {
        name:
          source === CHANNEL_VALUE
            ? channelInputName(
                controls.filter((c) =>
                  controlChannels(show, c, fixture).includes(channel.attribute),
                ),
              )
            : isEffect
              ? source
              : withPages(show, source),
        via: via ?? "",
        colour: isEffect ? SOURCE_COLOURS.effect : SOURCE_COLOURS.control,
        level: 0,
        winner: false,
        idle: true,
      };
      return [
        {
          fixture: fixture.id,
          name: flow.name,
          channel,
          chips: sent.length > 0 ? sent : [quiet],
          idle: sent.length === 0,
        },
      ];
    });
  });
}
