// The inputs connected to a fixture channel and the channels connected to a
// control, for the Signal flow view (FR-715, FR-716, Q-456). The engine
// reports the sources that send; this module finds everything that is
// connected in the show and keeps it in one stable order.
import type { Animation } from "../protocol/Animation";
import type { Attribute } from "../protocol/Attribute";
import type { ChainTarget } from "../protocol/ChainTarget";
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
import { groupChannelLabel } from "./mixing";
import { targetsOf } from "./pages";
import { pageNames } from "./placements";

/** The kinds of input, in the order they are listed. */
// @req FR-815, FR-839: effect instances follow the group channels; the animations
// and Session clips and devices stay after them until they are removed (Q-500).
// Instances that act after the mix come last.
const RANK = {
  hand: 0,
  scene: 1,
  control: 2,
  channelValue: 3,
  groupChannel: 4,
  effect: 5,
  animation: 6,
  session: 7,
  afterMix: 8,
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
  /** The names under which it changes the value without giving one. */
  modifies: string[];
}

function input(
  rank: number,
  name: string,
  label: string,
  colour: string,
  sends: Input["sends"],
  more: Partial<Input> = {},
): Input {
  return { rank, name, label, via: "", colour, sends, modifies: [], ...more };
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

/** The channels of `fixture` that `animation` changes, after the group routes. */
function animated(
  show: State,
  animation: Pick<Animation, "target" | "pattern" | "layer">,
  fixture: FixtureState,
): Attribute[] {
  const target = animation.target;
  const ids = "Group" in target ? members(show, target.Group) : target.Fixtures;
  if (!ids.includes(fixture.id)) return [];
  const pattern = animation.pattern;
  const COLOURS: Attribute[] = [
    "Red",
    "Green",
    "Blue",
    "White",
    "Amber",
    "Lime",
    "UV",
    "Cyan",
    "Magenta",
    "Yellow",
  ];
  const own: Attribute[] =
    pattern.type === "Shape"
      ? [pattern.attribute]
      : pattern.type === "Steps"
        ? COLOURS
        : ["Pan", "Tilt"];
  // A relative shape and a movement change the channel itself.
  const direct =
    pattern.type === "Movement" || (pattern.type === "Shape" && animation.layer === "Relative");
  return own.flatMap((attribute) => {
    if (!fixture.channels.includes(attribute)) return [];
    if (direct || !("Group" in target)) return [attribute];
    const channel = show.group_channels
      ?.find((g) => g.group === target.Group)
      ?.channels.find((c) => c.attribute === attribute);
    if (!channel) return [attribute];
    const to = channel.routes.find((r) => r.fixture === fixture.id)?.attribute;
    return to ? [to] : [];
  });
}

function actsOn(
  show: State,
  group: string | null,
  target: ChainTarget,
  fixture: number,
  attribute: Attribute,
): boolean {
  switch (target.type) {
    case "GroupChannel":
      return group !== null && routed(show, group, target.channel, fixture) === attribute;
    case "Channel":
      return target.fixture === fixture && target.attribute === attribute;
    case "Fixture":
      return target.fixture === fixture && (attribute === "Pan" || attribute === "Tilt");
    case "Group":
      return group !== null && (attribute === "Pan" || attribute === "Tilt");
  }
}

const allControls = (show: State) =>
  show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls);

/** The channels of each fixture a control is connected to. */
function controlChannels(show: State, control: Control, fixture: FixtureState): Attribute[] {
  const found = (
    reaches(control, show, []).find((r) => r.fixture.id === fixture.id)?.channels ?? []
  )
    // By address: a raw channel is named by its fixture, not its attribute.
    .flatMap((c) => fixture.channels[c.address - fixture.address] ?? [])
    .concat(
      targetsOf(control).flatMap((t) =>
        t.type === "Animation" && t.animation
          ? animated(show, { ...t.animation, layer: t.animation.layer }, fixture)
          : [],
      ),
    );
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

/** The Session clips and devices that act on the channel. */
function sessionInputs(show: State, fixture: FixtureState, attribute: Attribute): Input[] {
  const inputs: Input[] = [];
  const groupsOf = show.groups.filter((g) => g.fixtures.includes(fixture.id)).map((g) => g.name);
  const columns = show.session?.columns ?? [];
  for (const scene of show.scenes) {
    for (const [column, cell] of Object.entries(scene.clips ?? {})) {
      if (cell.type !== "Clip") continue;
      const scripted = groupsOf.includes(column) && cell.script?.attribute === attribute;
      const animations = (cell.animations ?? []).filter((a) =>
        animated(show, a, fixture).includes(attribute),
      );
      if (!scripted && animations.length === 0) continue;
      const playing = columns.find((c) => c.name === column)?.playing === scene.name;
      // What a playing clip does is reported as its script and animations.
      const names = playing
        ? [...(scripted ? ["Script"] : []), ...animations.map((a) => a.name)]
        : [];
      const label = `Clip ${scene.name} · ${column}`;
      inputs.push(
        input(
          RANK.session,
          label,
          label,
          SOURCE_COLOURS.animation,
          (s) => s.kind === "Animation" && names.includes(s.name),
          { modifies: names },
        ),
      );
    }
  }
  for (const [column, chain] of Object.entries(show.session?.chains ?? {})) {
    const group = groupsOf.includes(column) ? column : null;
    for (const d of chain.devices) {
      if (!d.acts_on.some((t) => actsOn(show, group, t, fixture.id, attribute))) continue;
      const label = `Device ${d.name} · ${column}`;
      inputs.push(
        input(
          RANK.session,
          label,
          label,
          SOURCE_COLOURS.animation,
          byName("Animation", d.name),
          d.on ? { modifies: [d.name] } : {},
        ),
      );
    }
  }
  return inputs;
}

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
    .filter((instance) => instanceChannels(show, instance, fixture).includes(attribute))
    .map((instance) =>
      input(
        actsAfterMix(show, instance) ? RANK.afterMix : RANK.effect,
        instance.name,
        instance.name,
        SOURCE_COLOURS.animation,
        byName("Effect", instance.name),
      ),
    );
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
  inputs.push(...effectInputs(show, fixture, attribute));
  for (const a of show.animations ?? []) {
    if (!animated(show, a, fixture).includes(attribute)) continue;
    inputs.push(
      input(RANK.animation, a.name, a.name, SOURCE_COLOURS.animation, byName("Animation", a.name), {
        modifies: [a.name],
      }),
    );
  }
  return [...inputs, ...sessionInputs(show, fixture, attribute)];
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
          : source.kind === "Animation"
            ? RANK.animation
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

/** The chip of an input that gives no value: idle, or only changing it. */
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
    const acting = own.length > 0 || i.modifies.some((m) => channel.modifiers.includes(m));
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
  /** Whether the control, animation or instance sends nothing to the channel now. */
  idle: boolean;
}

/**
 * The channels the control, animation or effect instance `source` is
 * connected to, in patch order and then channel order, with what it sends
 * there. `flows` are the reports of the fixtures; `kind` tells a control and
 * an instance of the same name apart.
 */
// @req FR-716, FR-840
export function controlRows(
  show: State,
  flows: FixtureFlow[],
  source: string,
  kind: "control" | "animation" | "effect" = "control",
): ControlRow[] {
  const isEffect = kind === "effect";
  const controls = isEffect
    ? []
    : source === CHANNEL_VALUE
      ? channelFaders(show)
      : allControls(show).filter((c) => c.name === source);
  const animation = isEffect ? undefined : show.animations?.find((a) => a.name === source);
  // A control that starts an animation or an instance sends through it.
  const started = controls.flatMap((c) => targetsOf(c));
  const effects = new Set(
    isEffect ? [source] : started.flatMap((t) => (t.type === "Effect" ? [t.name] : [])),
  );
  const others = new Set(
    isEffect ? [] : [source, ...started.flatMap((t) => (t.type === "Animation" ? [t.name] : []))],
  );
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
      ...(animation ? animated(show, animation, fixture) : []),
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
      const acting = sent.length === 0 && names.some((n) => channel.modifiers.includes(n));
      if (sent.length === 0 && !acting && !linked.has(channel.attribute)) return [];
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
        colour: animation || isEffect ? SOURCE_COLOURS.animation : SOURCE_COLOURS.control,
        level: 0,
        winner: false,
        ...(acting ? { noValue: true } : { idle: true }),
      };
      return [
        {
          fixture: fixture.id,
          name: flow.name,
          channel,
          chips: sent.length > 0 ? sent : [quiet],
          idle: sent.length === 0 && !acting,
        },
      ];
    });
  });
}
