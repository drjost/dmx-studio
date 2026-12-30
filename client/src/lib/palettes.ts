// Colour palettes (ADR-0121): the colour names all palettes share, the master
// palette that resolves them and the logic of the Palettes panel on Live.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Palette } from "../protocol/Palette";
import type { PaletteChange } from "../protocol/PaletteChange";
import type { Rgb } from "../protocol/Rgb";
import type { State } from "../protocol/State";
import { usedLinks } from "./actions";
import { shownName } from "./controlname";

/** The CSS colour `#rrggbb` of red, green and blue in percent. */
export function cssColour(colour: Rgb): string {
  const hex = (percent: number) =>
    Math.round((Math.min(100, Math.max(0, percent)) / 100) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${hex(colour.red)}${hex(colour.green)}${hex(colour.blue)}`;
}

/** Black and white as `cssColour` writes them, for colour fields and dark fixtures. */
export const BLACK_HEX = cssColour({ red: 0, green: 0, blue: 0 });
export const WHITE_HEX = cssColour({ red: 100, green: 100, blue: 100 });

/** Red, green and blue in percent of a CSS colour `#rrggbb`. */
export function rgbOf(css: string): Rgb {
  const part = (i: number) =>
    Math.round((parseInt(css.slice(1 + 2 * i, 3 + 2 * i), 16) / 255) * 1000) / 10;
  return { red: part(0), green: part(1), blue: part(2) };
}

/** Hue 0 to 360, saturation and brightness 0 to 1. */
export interface Hsv {
  h: number;
  s: number;
  v: number;
}

/** Red, green and blue in percent of a hue, saturation and brightness. */
// @req FR-942
export function hsvToRgb({ h, s, v }: Hsv): Rgb {
  const part = (n: number) => {
    const k = (n + h / 60) % 6;
    return Math.round(v * (1 - s * Math.max(0, Math.min(k, 4 - k, 1))) * 1000) / 10;
  };
  return { red: part(5), green: part(3), blue: part(1) };
}

/** Hue, saturation and brightness of red, green and blue in percent. */
// @req FR-942
export function rgbToHsv({ red, green, blue }: Rgb): Hsv {
  const max = Math.max(red, green, blue);
  const span = max - Math.min(red, green, blue);
  let h = 0;
  if (span > 0) {
    if (max === red) h = ((green - blue) / span + 6) % 6;
    else if (max === green) h = (blue - red) / span + 2;
    else h = (red - green) / span + 4;
  }
  return { h: h * 60, s: max === 0 ? 0 : span / max, v: max / 100 };
}

/** The text of the top bar button that opens the panel. */
// @req FR-937
export function paletteButtonLabel(show: State): string {
  return show.master_palette === undefined ? "Palettes" : `Palettes · ${show.master_palette}`;
}

export type PaletteMode = "Use" | "Edit";

/** The modes of the panel: on a phone palettes are not edited. */
// @req FR-937, FR-949
export function paletteModes(phone: boolean): PaletteMode[] {
  return phone ? ["Use"] : ["Use", "Edit"];
}

/** The colours of `palette` in the order of the colour names; null where it lacks one. */
// @req FR-938, FR-935
export function stripOf(show: State, palette: Palette): (string | null)[] {
  return swatchesOf(show, palette).map((s) => s.css);
}

/** One colour name as a palette shows it. */
export interface Swatch {
  name: string;
  /** The name, marked if the palette lacks it. */
  label: string;
  css: string | null;
}

/** Every colour name with the colour `palette` gives it. */
// @req FR-930, FR-935
export function swatchesOf(show: State, palette: Palette): Swatch[] {
  return (show.colour_names ?? []).map((name) => {
    const colour = palette.colours.find((c) => c.name === name)?.colour;
    return colour
      ? { name, label: name, css: cssColour(colour) }
      : { name, label: `${name} · missing`, css: null };
  });
}

/** The colour names the palette `palette` lacks. */
// @req FR-935
export function missingOf(show: State, palette: string): string[] {
  return show.missing_colours?.[palette] ?? [];
}

/** The line under a palette that lacks colour names. */
// @req FR-935, FR-938
export function gapText(missing: string[]): string | null {
  if (missing.length === 0) return null;
  return `No ${missing.join(", ")}: it keeps its colour from the palette before.`;
}

/** The message that makes `palette` the master palette with the panel's Cut or Fade. */
// @req FR-933, FR-938
export function switchMessage(palette: string): ClientMessage {
  return { type: "SwitchMasterPalette", palette };
}

export const DEFAULT_CHANGE: PaletteChange = { fade: true, fade_ms: 2000 };

/** "Cut", or "Fade 2 s". */
// @req FR-934
export function changeLabel(change: PaletteChange): string {
  return change.fade ? `Fade ${String(change.fade_ms / 1000)} s` : "Cut";
}

/** Cut, or a fade over `seconds`, kept from 0.1 to 30 s. */
// @req FR-934
export function changeOf(fade: boolean, seconds: number): PaletteChange {
  const ms = Number.isFinite(seconds) ? Math.round(seconds * 1000) : DEFAULT_CHANGE.fade_ms;
  return { fade, fade_ms: Math.min(30_000, Math.max(100, ms)) };
}

/** The text at the foot of the panel. */
// @req FR-937, FR-949
export function footerText(
  mode: PaletteMode,
  change: PaletteChange,
  phone = false,
  example = "Primary 1",
): string {
  if (phone) {
    return "Tap a palette to switch everything to it; tap a colour to set it. Palettes are edited on a tablet or computer.";
  }
  if (mode === "Edit") {
    return "Every palette uses the same colour names. Press a colour to change it, drag ⋮⋮ to reorder, type over a name to rename. A missing name is marked; until you add it, that colour keeps the one it had.";
  }
  const how = change.fade ? `fading over ${String(change.fade_ms / 1000)} s` : "at once";
  return `Fixtures, scenes and effects remember the colour name, such as “${example}”. Pick another master palette and everything that uses a name takes that palette’s colour of the same name (${how}).`;
}

/** A target chip: the selection (`group` null) or a group. */
export interface ApplyTarget {
  group: string | null;
  label: string;
  count: number;
}

/** The chips of "Colour goes to". */
// @req FR-939
export function applyTargets(show: State, selection: number[]): ApplyTarget[] {
  return [
    { group: null, label: `Selection · ${String(selection.length)}`, count: selection.length },
    ...show.groups.map((g) => ({
      group: g.name,
      label: `${g.name} (${String(g.fixtures.length)})`,
      count: g.fixtures.length,
    })),
  ];
}

/** The message a tapped swatch sends; none for an empty selection. */
// @req FR-936, FR-939
export function applyMessage(
  group: string | null,
  selection: number[],
  colour: string,
): ClientMessage | null {
  if (group !== null) return { type: "ApplyColourNameToGroup", group, colour };
  if (selection.length === 0) return null;
  return { type: "ApplyColourName", fixtures: selection, colour };
}

/**
 * What a name typed over `current` does: the new name, nothing if it is
 * unchanged, or the reason the old name stays (FR-226, as the server says it).
 */
// @req FR-940
export function checkName(
  kind: "palette" | "colour" | "group",
  typed: string,
  current: string,
  taken: string[],
): { name?: string; error?: string } {
  const name = typed.trim();
  if (name === current) return {};
  if (name === "") return { error: `A ${kind} needs a name.` };
  if (taken.includes(name)) return { error: `A ${kind} named “${name}” already exists.` };
  return { name };
}

/** The index of the tile under the point, where a dragged colour goes. */
// @req FR-943
export function dropIndex(
  boxes: { left: number; top: number; width: number; height: number }[],
  x: number,
  y: number,
): number | null {
  const at = boxes.findIndex(
    (b) => x >= b.left && x <= b.left + b.width && y >= b.top && y <= b.top + b.height,
  );
  return at < 0 ? null : at;
}

/** The name in `after` that `before` does not have. */
// @req FR-944, FR-946
export function addedName(before: string[], after: string[]): string | undefined {
  return after.find((n) => !before.includes(n));
}

/** The name the server gives the next new colour. */
// @req FR-944, FR-954
export function nextColourName(names: string[]): string {
  let n = names.length + 1;
  while (names.includes(`Colour ${String(n)}`)) n += 1;
  return `Colour ${String(n)}`;
}

/** A deletion: the question to confirm first, if any, and the message to send. */
export interface Deletion {
  question: string | null;
  message: ClientMessage;
}

/** The controls and Session cells that switch to the palette, and the master. */
// @req FR-396, FR-948
export function paletteDeletion(show: State, name: string): Deletion {
  const users = show.master_palette === name ? ["the project as its master palette"] : [];
  for (const control of show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls)) {
    const links = usedLinks(control);
    if (links.some((l) => l.type === "MasterPalette" && l.palette === name)) {
      users.push(`the control “${shownName(control)}”`);
    }
  }
  for (const scene of show.scenes) {
    for (const [column, cell] of Object.entries(scene.clips ?? {})) {
      if (cell?.type === "Palette" && cell.palette === name) {
        users.push(`the Session cell of “${scene.name}” in “${column}”`);
      }
    }
  }
  const question = users.length > 0 ? `Palette “${name}” is used by ${users.join(", ")}.` : null;
  return {
    question,
    message: { type: "DeletePalette", name, confirmed: question !== null },
  };
}

/** The scenes and effects that refer to the colour name, before it is removed everywhere. */
// @req FR-953
export function nameRemoval(show: State, name: string): Deletion {
  const users = show.scenes
    .filter((s) => s.colours?.some((c) => c.colour === name))
    .map((s) => `the scene “${s.name}”`);
  for (const definition of show.effects?.definitions ?? []) {
    const named = (definition.steps ?? []).some((step) =>
      (step.colours ?? []).some(
        (c) => ("Name" in c && c.Name === name) || ("Palette" in c && c.Palette.colour === name),
      ),
    );
    if (named) users.push(`the effect “${definition.name}”`);
  }
  const question =
    users.length > 0 ? `Colour name “${name}” is used by ${users.join(", ")}.` : null;
  return {
    question,
    message: { type: "RemoveColourName", name, confirmed: question !== null },
  };
}
