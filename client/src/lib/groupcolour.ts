// The automatic group channel Colour (FR-725) and the colour picker control as
// its remote (FR-726). "Colour" is no stored channel: it stands for the
// automatic group channels Red, Green and Blue of a group, so picking a colour
// sends to those three and a link to it is a GroupChannel link named "Colour".
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { Rgb } from "../protocol/Rgb";
import type { State } from "../protocol/State";
import { groupChannelFaderMessage } from "./mixing";
import { targetsOf } from "./pages";

/** The name of the group channel; the server keeps it free of own channels. */
export const COLOUR_CHANNEL = "Colour";

/** The group channels it stands for; white, amber, lime and UV stay (Q-458). */
export const COLOUR_PARTS = [
  ["Red", "red"],
  ["Green", "green"],
  ["Blue", "blue"],
] as const;

/** Whether every fixture of the group has red, green and blue. */
// @req FR-725
export function hasGroupColour(show: State, group: string): boolean {
  const channels = show.group_channels?.find((g) => g.group === group)?.channels ?? [];
  return (
    COLOUR_PARTS.every(([name]) =>
      channels.some((c) => c.name === name && c.kind === "Automatic"),
    ) && !channels.some((c) => c.name === COLOUR_CHANNEL)
  );
}

/**
 * The red, green and blue the fixtures of the group show now, in percent and
 * averaged: the mixed value, or the DMX value of a channel set by hand.
 */
// @req FR-725, FR-726
export function groupColourOf(show: State, group: string): Rgb {
  const members = show.groups.find((g) => g.name === group)?.fixtures ?? [];
  const fixtures = show.fixtures.filter((f) => members.includes(f.id));
  const result: Rgb = { red: 0, green: 0, blue: 0 };
  if (fixtures.length === 0) return result;
  for (const [attribute, part] of COLOUR_PARTS) {
    const sum = fixtures.reduce((total, f) => {
      const offset = f.channels.indexOf(attribute);
      const universe = show.universes.find((u) => u.universe === f.universe);
      if (offset >= 0 && universe?.set_channels.includes(f.address + offset)) {
        return total + ((universe.values[f.address + offset - 1] ?? 0) / 255) * 100;
      }
      return total + (f.levels[attribute] ?? 0);
    }, 0);
    result[part] = Math.round((sum / fixtures.length) * 10) / 10;
  }
  return result;
}

/** What moving the group channels Red, Green and Blue to the colour sends. */
// @req FR-725
export function groupColourMessages(group: string, colour: Rgb): ClientMessage[] {
  return COLOUR_PARTS.map(([name, part]) => groupChannelFaderMessage(group, name, colour[part]));
}

/** The groups whose colour a colour picker is linked to. */
export function colourLinks(control: Control): string[] {
  if (control.kind !== "ColourPicker") return [];
  return targetsOf(control).flatMap((t) =>
    t.type === "GroupChannel" && t.channel === COLOUR_CHANNEL ? [t.group] : [],
  );
}

/** The channel values a remote sends for the colour (FR-721). */
// @req FR-726
export function colourValueMessages(control: Control, colour: Rgb): ClientMessage[] {
  return colourLinks(control).flatMap((group) =>
    COLOUR_PARTS.map(([channel, part]): ClientMessage => ({
      type: "SetChannelValue",
      target: { type: "GroupChannel", group, channel },
      level: colour[part],
    })),
  );
}

/** The colour a linked picker shows: that of the first group it is linked to. */
// @req FR-726
export function remoteColour(control: Control, show: State): Rgb | undefined {
  const [group] = colourLinks(control);
  return group !== undefined && hasGroupColour(show, group)
    ? groupColourOf(show, group)
    : undefined;
}

/** Hue (0 to 360) and saturation (0 to 100) of a colour, its brightness aside. */
export function hueSaturation(colour: Rgb): { hue: number; saturation: number } {
  const { red: r, green: g, blue: b } = colour;
  const max = Math.max(r, g, b);
  const chroma = max - Math.min(r, g, b);
  if (max <= 0 || chroma <= 0) return { hue: 0, saturation: 0 };
  const sector =
    max === r
      ? ((g - b) / chroma + 6) % 6
      : max === g
        ? (b - r) / chroma + 2
        : (r - g) / chroma + 4;
  return { hue: Math.round(sector * 60), saturation: Math.round((chroma / max) * 100) };
}
