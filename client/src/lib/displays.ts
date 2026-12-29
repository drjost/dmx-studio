// Live displays (FR-906 to FR-915): read-only controls that show what the
// lights send. Free of the DOM, so that it can be tested.
import { addressText } from "./format";
import { NO_SCENE } from "./scenes";
import { targetsText } from "./effects";
import type { Control } from "../protocol/Control";
import type { ControlKind } from "../protocol/ControlKind";
import type { Display } from "../protocol/Display";
import type { DisplayLayout } from "../protocol/DisplayLayout";
import type { FixtureState } from "../protocol/FixtureState";
import type { Layout } from "../protocol/Layout";
import type { MeterSource } from "../protocol/MeterSource";
import type { State } from "../protocol/State";
import type { ValueShown } from "../protocol/ValueShown";
import { groupChannelLabel } from "./mixing";
import { updateControl, type DrawerItem, type Edit } from "./pages";
import { barAndBeat, beatNow, sessionOf, tempoOf } from "./session";
import { BEATS_PER_BAR } from "./tempo";

/** A kind of display, as the drawer offers it (FR-906). */
export interface DisplayKind {
  kind: ControlKind;
  name: string;
  description: string;
  w: number;
  h: number;
}

/** The four display kinds with their default sizes (FR-906). */
// @req FR-906
export const DISPLAY_KINDS: DisplayKind[] = [
  {
    kind: "FixtureColours",
    name: "Fixture colours",
    description: "One tile per fixture of a group: colour and brightness as sent.",
    w: 4,
    h: 1,
  },
  {
    kind: "FixturePlan",
    name: "Fixture plan",
    description: "The same tiles placed by stage position.",
    w: 3,
    h: 2,
  },
  {
    kind: "LevelMeter",
    name: "Level meter",
    description: "Read-only bars for channels, group channels or effect outputs.",
    w: 2,
    h: 2,
  },
  {
    kind: "Status",
    name: "Status",
    description: "Tempo and beat, current scene, running effects and the speed master.",
    w: 2,
    h: 2,
  },
];

/** The group Displays of the Controls tab of the drawer. */
// @req FR-906
export function displayItems(): { name: string; description: string; item: DrawerItem }[] {
  return DISPLAY_KINDS.map((k) => ({
    name: k.name,
    description: k.description,
    item: { type: "Kind", kind: k.kind },
  }));
}

/** What the page panel says about the standard controls of the drawer. */
// @req FR-906
export function standardControlsHint(): string {
  const names = DISPLAY_KINDS.map((k) => k.name.toLowerCase());
  return (
    "Drawer › Controls: fader, button, colour picker, colour mixer, XY pad, positions, knob, " +
    `crossfader, gobo wheel, label, and the displays ${names.slice(0, -1).join(", ")} and ` +
    `${names[names.length - 1]}. Drop one on the page; give a control its targets here, ` +
    "and a display what it shows."
  );
}

/** Whether the control is a display: it shows values and sets none (FR-907). */
// @req FR-907
export function isDisplay(control: Pick<Control, "kind">): boolean {
  return DISPLAY_KINDS.some((k) => k.kind === control.kind);
}

/** The settings of a display with every default filled in. */
export interface Settings {
  group: string | null;
  meters: MeterSource[];
  shown: ValueShown;
  layout: DisplayLayout;
  intensity_bar: boolean;
  tap_values: boolean;
  names: boolean;
}

/** The source and options of a display; one not stored has its default (FR-915). */
// @req FR-901, FR-908, FR-915
export function displayOf(control: Control): Settings {
  const d: Partial<Display> = control.display ?? {};
  return {
    group: d.group ?? null,
    meters: d.meters ?? [],
    shown: d.shown ?? "Output",
    layout: d.layout ?? "Row",
    intensity_bar: d.intensity_bar ?? true,
    tap_values: d.tap_values ?? true,
    names: d.names ?? false,
  };
}

/** Changes the settings of the display `at` of page `index` (FR-908). */
// @req FR-908
export function setDisplay(
  layout: Layout,
  index: number,
  at: number,
  change: Partial<Settings>,
): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return { layout, error: "There is no such control." };
  const { group, ...rest } = { ...displayOf(control), ...change };
  const display: Display = group === null ? rest : { ...rest, group };
  return updateControl(layout, index, at, { display });
}

/** The label of a display without one of its own: its group and what it is. */
export function displayLabel(control: Control): string {
  const { group } = displayOf(control);
  if (control.kind === "LevelMeter") return "Levels";
  const name = DISPLAY_KINDS.find((k) => k.kind === control.kind)?.name ?? control.kind;
  if (control.kind === "Status" || group === null) return name;
  return `${group} · ${control.kind === "FixturePlan" ? "plan" : "colours"}`;
}

// ---- Tiles (FR-909, FR-910) ----

export interface Tile {
  fixture: number;
  name: string;
  /** Its place in the group, from 1. */
  number: number;
}

function fixturesOfGroup(show: State, group: string | null): FixtureState[] {
  const ids = show.groups.find((g) => g.name === group)?.fixtures ?? [];
  return ids.flatMap((id) => show.fixtures.find((f) => f.id === id) ?? []);
}

/** One tile per fixture of the group, in the order of the group. */
// @req FR-909
export function tilesOf(show: State, group: string | null): Tile[] {
  return fixturesOfGroup(show, group).map((f, i) => ({
    fixture: f.id,
    name: f.name,
    number: i + 1,
  }));
}

/** Tiles per row of a grid (FR-909, FR-914). */
const GRID_COLUMNS = 6;

/** How many tiles stand in one row. */
// @req FR-909, FR-914
export function tileColumns(layout: DisplayLayout, count: number, phone: boolean): number {
  return phone || layout === "Grid" ? GRID_COLUMNS : Math.max(1, count);
}

/** The tile whose values are open after a tap on `fixture` (FR-910). */
// @req FR-910
export function toggleTile(open: number | null, fixture: number, tap: boolean): number | null {
  return tap && open !== fixture ? fixture : null;
}

/** What a display shows of one fixture, from the server's mix (ADR-0120). */
export interface LightReading {
  /** `#rrggbb`, without the intensity. */
  colour: string;
  /** Brightness from 0 to 1. */
  intensity: number;
  /** The values from 0 to 255 of the channels the fixture has. */
  red: number | undefined;
  green: number | undefined;
  blue: number | undefined;
  dimmer: number | undefined;
  /** The source that wins the colour, as the Channels view names it. */
  source: string | null;
}

/** The text of an open tile (FR-910). */
// @req FR-910
export function tileDetails(
  show: State,
  fixture: number,
  reading: LightReading,
): { name: string; values: string; source: string } {
  return {
    name: show.fixtures.find((f) => f.id === fixture)?.name ?? `Fixture ${fixture}`,
    values: (
      [
        ["R", reading.red],
        ["G", reading.green],
        ["B", reading.blue],
        ["Dim", reading.dimmer],
      ] as const
    )
      .filter(([, v]) => v !== undefined)
      .map(([name, v]) => `${name} ${v}`)
      .join(" · "),
    source: reading.source === null ? "" : `from ${reading.source}`,
  };
}

// ---- Plan (FR-911) ----

/** One tile of the margin around the fixtures: a cell of the stage plan. */
const MARGIN = { x: 1 / 16, y: 1 / 9 };

export interface Plan {
  /** The placed fixtures with their place in the shown area in percent. */
  placed: (Tile & { x: number; y: number })[];
  unplaced: Tile[];
  /** No fixture of the group is on the stage plan. */
  nonePlaced: boolean;
}

/** The fixtures of the group where they stand on the stage, the area around them (Q-523). */
// @req FR-911
export function planOf(show: State, group: string | null): Plan {
  const places = new Map((show.placements ?? []).map((p) => [p.fixture, p]));
  const tiles = tilesOf(show, group);
  const found = tiles.flatMap((t) => {
    const at = places.get(t.fixture);
    return at ? [{ ...t, x: at.x, y: at.y }] : [];
  });
  const scale = (values: number[], margin: number) => {
    const low = Math.min(...values) - margin;
    const span = Math.max(...values) + margin - low;
    return (v: number) => ((v - low) / span) * 100;
  };
  const x = scale(
    found.map((f) => f.x),
    MARGIN.x,
  );
  const y = scale(
    found.map((f) => f.y),
    MARGIN.y,
  );
  return {
    placed: found.map((f) => ({ ...f, x: x(f.x), y: y(f.y) })),
    unplaced: tiles.filter((t) => !places.has(t.fixture)),
    nonePlaced: found.length === 0,
  };
}

// ---- Level meter (FR-912) ----

export interface Bar {
  key: string;
  name: string;
  /** Percent, or null while the value is not known. */
  percent: number | null;
}

function meterName(show: State, source: MeterSource): string {
  switch (source.type) {
    case "Channel": {
      const { universe, channel } = source;
      const fixture = show.fixtures.find(
        (f) =>
          f.universe === universe &&
          channel >= f.address &&
          channel < f.address + f.channels.length,
      );
      const attribute = fixture?.channels[channel - fixture.address];
      return fixture && attribute
        ? `${fixture.name} · ${attribute}`
        : addressText(universe, channel);
    }
    case "GroupChannel":
      return `${source.group} · ${groupChannelLabel(show, source.group, source.channel)}`;
    case "Output":
      return `${source.instance} · ${source.output}`;
  }
}

/** The bars of a level meter; `values` are in percent, in the order of its sources. */
// @req FR-912
export function meterBars(show: State, control: Control, values: (number | undefined)[]): Bar[] {
  return displayOf(control).meters.map((source, i) => {
    const value = values[i];
    return {
      key: `${i}-${JSON.stringify(source)}`,
      name: meterName(show, source),
      percent: value === undefined ? null : Math.round(value),
    };
  });
}

// ---- Status (FR-913) ----

export interface StatusView {
  bpm: number;
  /** The current beat of the bar, from 1. */
  beat: number;
  beats: number;
  bar: number;
  scene: string;
  effects: { name: string; group: string }[];
  speed: number;
  grandMaster: number;
}

function statusScene(show: State): string {
  const name = show.status_scene;
  // @req FR-1420
  if (!name) return show.current_scene === undefined ? NO_SCENE : "None";
  return show.scene_modified && name === show.current_scene ? `${name} modified` : name;
}

/** What a Status display shows at `nowMs`. */
// @req FR-913
export function statusView(show: State, nowMs: number): StatusView {
  const bpm = tempoOf(show);
  const { bar, beat } = barAndBeat(beatNow(sessionOf(show), bpm, nowMs));
  const running = new Set(show.running_effects ?? []);
  return {
    bpm: Math.round(bpm),
    beat,
    beats: BEATS_PER_BAR,
    bar,
    // @req FR-1146
    scene: statusScene(show),
    effects: (show.effects?.instances ?? [])
      .filter((i) => running.has(i.name))
      .map((i) => ({ name: i.name, group: targetsText(show, i) })),
    speed: Math.round(show.speed_master ?? 100),
    grandMaster: Math.round(show.grand_master),
  };
}

// ---- Phone (FR-914) ----

/** The first Status display of a page: its tempo and beat stand in the top bar. */
// @req FR-914
export function phoneStatus(controls: Control[]): Control | undefined {
  return [...controls].sort((a, b) => a.y - b.y || a.x - b.x).find((c) => c.kind === "Status");
}

/** The height of one row of the phone grid and the gap between rows, in pixels. */
const ROW = 54;
const GAP = 8;

const rowsFor = (pixels: number) => Math.max(2, Math.ceil((pixels + GAP) / (ROW + GAP)));

/** Rows a display needs on the phone; other controls are not its concern. */
// @req FR-914
export function displayMinHeight(control: Control, show: State): number {
  switch (control.kind) {
    case "FixtureColours": {
      const rows = Math.ceil(tilesOf(show, displayOf(control).group).length / GRID_COLUMNS);
      return rowsFor(34 + rows * 46 + 12);
    }
    // The width of the phone at the proportions of the stage plan, 16 : 9.
    case "FixturePlan":
      return rowsFor(34 + 206 + (planOf(show, displayOf(control).group).unplaced.length ? 60 : 0));
    case "LevelMeter":
      return 3;
    case "Status":
      // Title, scene and the heading of the effects, then a line for each.
      return rowsFor(90 + 22 * Math.max(1, show.running_effects?.length ?? 0));
    default:
      return 2;
  }
}
