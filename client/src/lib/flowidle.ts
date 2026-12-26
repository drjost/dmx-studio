// Sources that could give a fixture channel a value but send nothing at the
// moment, for the Signal flow view (FR-700, Q-450). The engine reports the
// sources that send; this module finds the others in the show.
import type { Attribute } from "../protocol/Attribute";
import type { ChainTarget } from "../protocol/ChainTarget";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { State } from "../protocol/State";
import { CHANNEL_VALUE, channelFaders, channelInputName, isChannelRemote } from "./channelvalue";
import { pageNames } from "./placements";
import { SOURCE_COLOURS, type SourceChip } from "./flowboard";
import { reaches } from "./linking";

function idle(name: string, via: string, colour: string): SourceChip {
  return { name, via, colour, level: 0, winner: false, idle: true };
}

/** The route of the group channel `channel` of `group` to `fixture`, if any. */
function routed(show: State, group: string, channel: string, fixture: number): Attribute | null {
  const state = show.group_channels
    ?.find((g) => g.group === group)
    ?.channels.find((c) => c.name === channel);
  return state?.routes.find((r) => r.fixture === fixture)?.attribute ?? null;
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
      return target.fixture === fixture;
    case "Group":
      return attribute === "Pan" || attribute === "Tilt";
  }
}

/**
 * The chips of the sources that could give `channel` of the fixture a value
 * but send nothing now: scenes that hold the channel, controls that reach
 * it, Session clips and devices that act on it. None of them wins; the
 * caller shows them below the sources that send.
 */
// @req FR-700
export function idleSourceChips(show: State, fixture: number, channel: FlowChannel): SourceChip[] {
  const attribute = channel.attribute;
  const sending = new Set(channel.sources.map((s) => s.name));
  const chips: SourceChip[] = [];
  const add = (chip: SourceChip) => {
    if (!chips.some((c) => c.name === chip.name)) chips.push(chip);
  };
  for (const scene of show.scenes) {
    if (sending.has(scene.name)) continue;
    if (scene.values.some((v) => v.fixture === fixture && v.attribute === attribute)) {
      add(idle(`Scene ${scene.name}`, "", SOURCE_COLOURS.scene));
    }
  }
  const fixtureState = show.fixtures.find((f) => f.id === fixture);
  for (const control of show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls)) {
    if (sending.has(control.name) || isChannelRemote(control) || !fixtureState) continue;
    const reach = reaches(control, show, []).find((r) => r.fixture.id === fixture);
    if (!reach?.channels.some((c) => c.function === attribute)) continue;
    const link = (control.targets ?? []).find(
      (t) =>
        t.type === "GroupChannel" &&
        routed(show, t.group, t.channel === "Colour" ? attribute : t.channel, fixture) ===
          attribute,
    );
    const via = link?.type === "GroupChannel" ? `→ ${link.group} · ${link.channel}` : "";
    // @req FR-720
    const pages = pageNames(show.layouts, control.name);
    const name = pages.length > 0 ? `${control.name} · ${pages.join(", ")}` : control.name;
    add(idle(name, via, SOURCE_COLOURS.control));
  }
  // @req FR-723: one input for the channel value faders that reach the channel.
  if (fixtureState && !sending.has(CHANNEL_VALUE)) {
    const faders = channelFaders(show).filter((c) =>
      reaches(c, show, [])
        .find((r) => r.fixture.id === fixture)
        ?.channels.some((x) => x.function === attribute),
    );
    if (faders.length > 0) add(idle(channelInputName(faders), "", SOURCE_COLOURS.control));
  }
  const groupsOf = show.groups.filter((g) => g.fixtures.includes(fixture)).map((g) => g.name);
  const columns = show.session?.columns ?? [];
  const playing = (column: string, scene: string) =>
    columns.find((c) => c.name === column)?.playing === scene;
  for (const scene of show.scenes) {
    for (const [column, cell] of Object.entries(scene.clips ?? {})) {
      if (cell.type !== "Clip" || playing(column, scene.name)) continue;
      const own = groupsOf.includes(column);
      const scripted = own && cell.script?.attribute === attribute;
      const animated = (cell.animations ?? []).some((a) => {
        const on =
          "Group" in a.target
            ? groupsOf.includes(a.target.Group)
            : a.target.Fixtures.includes(fixture);
        return on && a.pattern.type === "Shape" && a.pattern.attribute === attribute;
      });
      if (scripted || animated) {
        add(idle(`Clip ${scene.name} · ${column}`, "", SOURCE_COLOURS.animation));
      }
    }
  }
  for (const [column, chain] of Object.entries(show.session?.chains ?? {})) {
    const group = groupsOf.includes(column) ? column : null;
    if (columns.find((c) => c.name === column)?.playing) {
      // A playing column sends through its devices that are on.
      for (const d of chain.devices.filter((d) => !d.on)) {
        if (d.acts_on.some((t) => actsOn(show, group, t, fixture, attribute))) {
          add(idle(`Device ${d.name} · ${column}`, "", SOURCE_COLOURS.animation));
        }
      }
      continue;
    }
    for (const d of chain.devices) {
      if (d.acts_on.some((t) => actsOn(show, group, t, fixture, attribute))) {
        add(idle(`Device ${d.name} · ${column}`, "", SOURCE_COLOURS.animation));
      }
    }
  }
  return chips;
}
