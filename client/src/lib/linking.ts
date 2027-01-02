// Linking controls to fixtures and channels (FR-414 to FR-425, FR-435 to
// FR-439, ADR-0074): the shaping of a fader or knob, the send amount of each
// target, what a control reaches per fixture, and the connection matrix.
// Free of the DOM.
import { addressText } from "./format";
import { attributeLevel, hasVirtualIntensity, VIRTUAL } from "./fixtureattributes";
import { mixRule } from "./flowfixture";
import type { ChannelRule } from "../protocol/ChannelRule";
import { actionSends, hasActions } from "./actions";
import type { Attribute } from "../protocol/Attribute";
import { GRID_CHANNELS } from "./colourgrid";
import type { Control } from "../protocol/Control";
import type { FixtureState } from "../protocol/FixtureState";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { ResponseCurve } from "../protocol/ResponseCurve";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { shownName } from "./controlname";
import { isDisplay } from "./displays";
import {
  behaviourOf,
  effectTargets,
  fixturesOf,
  hasFixtureTargets,
  levelOf,
  mixerChannels,
} from "./controls";
import type { EffectInstance } from "../protocol/EffectInstance";
import { fedInstances, groupMembers, instanceChannels } from "./mixing";
import { isChannelRemote } from "./channelvalue";
import { COLOUR_CHANNEL, COLOUR_PARTS, colourLinks, hasGroupColour } from "./groupcolour";
import { targetsOf } from "./pages";
import { pageNames } from "./placements";
import { linkKey } from "./targetpicker";
import { rowLines } from "./linkpanel";
import { masterFixtures, masterRows } from "./masters";
import { drivenByRows, hasOutputRows, isOutputControl, rowTargets, sameTarget } from "./rows";

/** Range, invert, curve and fan of a control, with their defaults (FR-416 to FR-419). */
export interface Shape {
  low: number;
  high: number;
  invert: boolean;
  curve: ResponseCurve;
  strength: number;
  fan: number;
}

export const DEFAULT_SHAPE: Shape = {
  low: 0,
  high: 100,
  invert: false,
  curve: "Linear",
  strength: 0,
  fan: 0,
};

/** The shaping of a control; what is missing has its default. */
export function shapeOf(control: Control): Shape {
  return { ...DEFAULT_SHAPE, ...control.shape };
}

const clamp = (v: number, low = 0, high = 100) => Math.min(high, Math.max(low, v));

/** A position x from 0 to 1 bent by the curve to the extent of its strength (FR-418, FR-363). */
export function curved(x: number, curve: ResponseCurve, strength: number): number {
  const s = clamp(strength) / 100;
  const f =
    curve === "SCurve"
      ? 3 * x * x - 2 * x * x * x
      : curve === "Square"
        ? x * x
        : curve === "Root"
          ? Math.sqrt(x)
          : x;
  return (1 - s) * x + s * f;
}

/**
 * The value a control gives its `index`-th of `count` fixtures at `level`
 * (0 to 100): curve, invert, range, fan, limit to 0 to 100% (FR-416 to
 * FR-419). The send amount is applied by the caller (FR-424).
 */
// @req FR-416, FR-417, FR-418, FR-419
export function shapedLevel(control: Control, level: number, index: number, count: number): number {
  const shape = shapeOf(control);
  let x = curved(clamp(level) / 100, shape.curve, shape.strength);
  if (shape.invert) x = 1 - x;
  let value = shape.low + x * (shape.high - shape.low);
  if (count > 1) value += shape.fan * (index / (count - 1) - 0.5);
  return Math.round(clamp(value) * 1e6) / 1e6;
}

/** Changes the shaping; the lower value never goes above the upper one (FR-416). */
// @req FR-416
export function setShape(control: Control, change: Partial<Shape>): Control {
  const next = { ...shapeOf(control), ...change };
  next.low = clamp(next.low);
  next.high = clamp(next.high);
  if (change.low !== undefined && next.low > next.high) next.low = next.high;
  else if (change.high !== undefined && next.high < next.low) next.high = next.low;
  next.strength = clamp(next.strength);
  next.fan = clamp(next.fan, -100, 100);
  const plain = JSON.stringify(next) === JSON.stringify(DEFAULT_SHAPE);
  const { shape: _old, ...rest } = control;
  void _old;
  return plain ? rest : { ...rest, shape: next };
}

/** The send amount of a target in percent; 100 where none is set (FR-424). */
// @req FR-1227
export function sendOf(control: Control, link: Link): number {
  const key = linkKey(link);
  return sendsOf(control).find((s) => s.target === key)?.amount ?? 100;
}

/** Whether all a control drives stands on output rows: an XY pad or colour mixer with rows. */
const outputRows = (control: Control) => isOutputControl(control) && hasOutputRows(control);

/** The send amounts, those of a button with lists as its actions have them. */
// @req FR-1054, FR-1227
const sendsOf = (control: Control) => {
  if (hasActions(control)) return actionSends(control);
  if (!drivenByRows(control) && !outputRows(control)) return control.sends ?? [];
  const rows = control.rows ?? [];
  return rowTargets(rows).map((target) => ({
    target: linkKey(target),
    amount: rows.find((r) => sameTarget(r.target, target))?.send ?? 100,
  }));
};

/** Sets the send amount of a target; 100 % removes the entry (FR-424, FR-425). */
// @req FR-1227
export function setSend(control: Control, link: Link, amount: number): Control {
  const key = linkKey(link);
  const others = sendsOf(control).filter((s) => s.target !== key);
  const value = clamp(Math.round(amount * 10) / 10);
  const sends = value >= 100 ? others : [...others, { target: key, amount: value }];
  const { sends: _old, ...rest } = control;
  void _old;
  return sends.length > 0 ? { ...rest, sends } : rest;
}

/** The control with the send amounts of the targets in `links` only (FR-433). */
// @req FR-433
export function keepSendsFor(control: Control, links: Link[]): Control {
  const keys = new Set(links.map(linkKey));
  const sends = (control.sends ?? []).filter((s) => keys.has(s.target));
  const { sends: _old, ...rest } = control;
  void _old;
  return sends.length > 0 ? { ...rest, sends } : rest;
}

/**
 * The send amount a fixture gets: that of its own target, else that of the
 * first group target it is a member of (FR-424).
 */
// @req FR-1227
export function fixtureSend(control: Control, show: State, fixture: number): number {
  const targets = targetsOf(control);
  const own = targets.find((t) => t.type === "Fixture" && t.fixture === fixture);
  if (own) return sendOf(control, own);
  for (const t of targets) {
    if (
      t.type === "Group" &&
      show.groups.find((g) => g.name === t.name)?.fixtures.includes(fixture)
    ) {
      return sendOf(control, t);
    }
  }
  return 100;
}

// ---- What a control reaches ----

const COLOUR_EXTRAS: Attribute[] = ["Amber", "Lime", "UV", "Cyan", "Magenta", "Yellow"];

/** The attributes the kind (and behaviour) of a control drives on fixtures. */
// @req FR-414, FR-710
export function drivenAttributes(control: Control): Attribute[] {
  // @req FR-1229: the attributes of the rows.
  if (drivenByRows(control)) {
    const found = (control.rows ?? []).flatMap((r): Attribute[] =>
      r.drive.to === "Attribute" ? [r.drive.attribute] : [],
    );
    return [...new Set(found)];
  }
  switch (control.kind) {
    case "PositionPad":
    case "Positions":
      return ["Pan", "Tilt"];
    // Colour controls also mix amber, lime, UV and cyan, magenta, yellow (FR-710).
    case "ColourPicker":
    case "ColourRow":
      return ["Red", "Green", "Blue", ...COLOUR_EXTRAS];
    // Its own values only, nothing is mixed (FR-1161).
    case "ColourGrid":
      return [
        ...GRID_CHANNELS.map(([attribute]) => attribute),
        ...(control.grid_intensity === undefined ? [] : ["Intensity" as const]),
      ];
    case "ColourMixer":
      return [...mixerChannels(control.mixer ?? "Rgb"), ...COLOUR_EXTRAS].filter(
        (c, i, all) => all.indexOf(c) === i,
      );
    case "GoboWheel":
      return ["Gobo"];
    case "Fader":
    case "Knob": {
      const b = behaviourOf(control);
      if (b === "Attribute") return control.attribute ? [control.attribute] : [];
      return b === "Level" ? ["Intensity"] : [];
    }
    case "Button":
      return behaviourOf(control) === "Flash" ? ["Intensity"] : [];
    default:
      return [];
  }
}

/** The attribute a control kind fixes, shown in place of a choice (FR-415); none where it is chosen. */
// @req FR-1242
export function fixedAttribute(control: Control): string | null {
  switch (control.kind) {
    case "PositionPad":
    case "Positions":
      return "Pan and tilt";
    case "ColourPicker":
    case "ColourRow":
    case "ColourGrid":
    case "ColourMixer":
      return "Colour channels";
    case "GoboWheel":
      return "Gobo";
    case "Fader":
      return behaviourOf(control) === "Level" ? "Intensity" : null;
    default:
      return null;
  }
}

/** The address of a virtual Intensity among reached channels: DMX counts from 1. */
// @req FR-1608
export const NO_ADDRESS = 0;

/** One channel a control drives. */
export interface ReachChannel {
  universe: number;
  /** `NO_ADDRESS` for a virtual Intensity. */
  address: number;
  function: string;
  /** The send amount of the row that drives it, on a control with rows. */
  send?: number;
}

/** A fixture a control reaches and the channels it drives there. */
export interface Reach {
  fixture: FixtureState;
  channels: ReachChannel[];
  /** The word of a matrix cell: Dim, Colour, RGBW, P/T, Zoom, … */
  word: string;
  /** Whether a group channel routes the fixture. */
  routed?: boolean;
  /**
   * Set when a raw channel, a group channel or an effect instance, not an
   * attribute, reaches the fixture.
   */
  via?: "raw" | "group channel" | "effect";
  /** Why no channel is driven, if so. */
  note?: string;
  /** Reached by link rows: its words are listed with commas (FR-1229). */
  perRow?: boolean;
}

/** The address of a reached channel in words. */
// @req FR-1608
export const reachedAddress = (universe: number, address: number) =>
  address === NO_ADDRESS ? VIRTUAL : addressText(universe, address);

function channelsOf(f: FixtureState, attributes: Attribute[]): ReachChannel[] {
  const patched = f.channels.flatMap((a, i) =>
    attributes.includes(a) ? [{ universe: f.universe, address: f.address + i, function: a }] : [],
  );
  // @req FR-1607
  return attributes.includes("Intensity") && hasVirtualIntensity(f)
    ? [{ universe: f.universe, address: NO_ADDRESS, function: "Intensity" }, ...patched]
    : patched;
}

/** What a colour mixer derives from its parts beside its rows. */
const DERIVED: Attribute[] = ["Lime", "Cyan", "Magenta", "Yellow"];

const memberOf = (show: State, target: Link, fixture: number) =>
  target.type === "Fixture"
    ? target.fixture === fixture
    : target.type === "Group" && groupMembers(show, target.name).includes(fixture);

function wordOf(attributes: Attribute[]): string {
  const has = (a: Attribute) => attributes.includes(a);
  if (attributes.length === 1 && has("Intensity")) return "Dim";
  if (has("Red") && has("Green") && has("Blue")) return has("White") ? "RGBW" : "Colour";
  if (has("Pan") && has("Tilt") && attributes.length === 2) return "P/T";
  return attributes.join("+");
}

const ownerOf = (show: State, universe: number, channel: number) =>
  show.fixtures.find(
    (f) =>
      f.universe === universe && channel >= f.address && channel < f.address + f.channels.length,
  );

/**
 * What a control reaches, per fixture in the order of its targets (FR-414,
 * FR-436, FR-437, FR-439). A fixture a target names but that has no channel
 * for the control has no channels and a note.
 */
// @req FR-414, FR-422, FR-423, FR-436, FR-1229
export function reaches(control: Control, show: State, selection: number[]): Reach[] {
  const out: Reach[] = [];
  const rows = drivenByRows(control) || outputRows(control) ? (control.rows ?? []) : undefined;
  const separator = rows ? ", " : " + ";
  const sendFor = (t: Link) => (rows ? { send: sendOf(control, t) } : {});
  const entry = (f: FixtureState): Reach => {
    let r = out.find((x) => x.fixture.id === f.id);
    if (!r) {
      r = { fixture: f, channels: [], word: "", ...(rows ? { perRow: true } : {}) };
      out.push(r);
    }
    return r;
  };
  const add = (r: Reach, channels: ReachChannel[], word: string) => {
    for (const c of channels) {
      if (!r.channels.some((x) => x.address === c.address && x.universe === c.universe)) {
        r.channels.push(c);
      }
    }
    if (channels.length > 0 && !r.word.split(separator).includes(word)) {
      r.word = r.word === "" ? word : `${r.word}${separator}${word}`;
    }
  };
  const attributes = drivenAttributes(control);
  const targets = targetsOf(control);
  // A picker that only remotes a group colour does not work on the selection (FR-726).
  const remoteOnly = colourLinks(control).length > 0 && !hasFixtureTargets(control);
  // @req FR-1227, FR-1229: each row on the fixtures of its own target; a
  // fixture's own row gives it its send amount, not that of its group.
  for (const row of rows ?? []) {
    const { target, drive } = row;
    if (target.type !== "Group" && target.type !== "Fixture") continue;
    if (drive.to !== "Attribute" && drive.to !== "Output") continue;
    const attribute = drive.attribute;
    const ids =
      target.type === "Fixture"
        ? [target.fixture]
        : (show.groups.find((g) => g.name === target.name)?.fixtures ?? []);
    for (const id of ids) {
      const f = show.fixtures.find((x) => x.id === id);
      if (!f) continue;
      const r = entry(f);
      const channels = channelsOf(f, [attribute]).map((c) => ({
        ...c,
        function: channelName(show, f.id, c.function),
        send: row.send ?? 100,
      }));
      if (target.type === "Fixture") {
        for (const c of channels) {
          const found = r.channels.find((x) => x.address === c.address);
          if (found) found.send = c.send;
        }
      }
      add(r, channels, attribute === "Intensity" ? "Dim" : channelName(show, f.id, attribute));
    }
  }
  // @req FR-1239, FR-710: a mixer also derives lime, cyan, magenta and yellow.
  if (rows && control.kind === "ColourMixer") {
    for (const r of out) add(r, channelsOf(r.fixture, DERIVED), "Colour");
  }
  if (!rows && attributes.length > 0 && !remoteOnly) {
    for (const id of fixturesOf(control, show, selection)) {
      const f = show.fixtures.find((x) => x.id === id);
      if (!f) continue;
      const r = entry(f);
      add(r, channelsOf(f, attributes), wordOf(attributes));
    }
  }
  // @req FR-1245: the parts of a colour picker beside its wheel.
  for (const row of control.kind === "ColourPicker" ? (control.rows ?? []) : []) {
    if (row.drive.to !== "Output") continue;
    for (const r of out) {
      if (!memberOf(show, row.target, r.fixture.id)) continue;
      add(r, channelsOf(r.fixture, [row.drive.attribute]), row.drive.attribute);
    }
  }
  for (const t of targets) {
    if (t.type === "Channel") {
      const f = ownerOf(show, t.universe, t.channel);
      if (!f) continue;
      // @req FR-714
      const function_ = channelName(show, f.id, f.channels[t.channel - f.address] ?? "Channel");
      const r = entry(f);
      if (r.word === "") r.via = "raw";
      const raw = {
        universe: t.universe,
        address: t.channel,
        function: function_,
        ...sendFor(t),
      };
      add(r, [raw], function_);
    } else if (t.type === "GroupChannel") {
      const members = show.groups.find((g) => g.name === t.group)?.fixtures ?? [];
      // The colour of a group stands for its red, green and blue channel (FR-726).
      const names: string[] =
        t.channel === COLOUR_CHANNEL && hasGroupColour(show, t.group)
          ? COLOUR_PARTS.map(([name]) => name)
          : [t.channel];
      const states = (show.group_channels?.find((g) => g.group === t.group)?.channels ?? []).filter(
        (c) => names.includes(c.name),
      );
      for (const id of members) {
        const f = show.fixtures.find((x) => x.id === id);
        if (!f) continue;
        const r = entry(f);
        const routes = states.flatMap(
          (s) => s.routes.find((x) => x.fixture === id)?.attribute ?? [],
        );
        if (routes.length > 0) {
          r.routed = true;
          if (r.word === "") r.via = "group channel";
          // @req FR-714
          const channels = channelsOf(f, routes).map((c) => ({
            ...c,
            function: channelName(show, f.id, c.function),
            ...sendFor(t),
          }));
          const [first] = routes;
          add(
            r,
            channels,
            routes.length === 1 && first ? channelName(show, f.id, first) : wordOf(routes),
          );
        } else if (r.routed === undefined) r.routed = false;
      }
    }
  }
  for (const r of out) {
    if (r.channels.length === 0) {
      r.note =
        r.routed === false
          ? "not routed: left alone"
          : drivenAttributes(control).length > 0 || targets.some((t) => t.type === "Group")
            ? "not on this fixture"
            : "no matching channel: left alone";
    }
  }
  return out;
}

/** A row of the table of the Link panel (FR-414). */
export interface LinkRow {
  fixture: number;
  name: string;
  channels: (ReachChannel & { out: number; unit: "%" | "DMX" })[];
  routed?: boolean;
  note?: string;
}

/** The table of the Link panel: per fixture the channels with function and output at `level` (FR-414). */
// @req FR-414, FR-1227
export function linkRows(
  control: Control,
  show: State,
  selection: number[],
  level: number,
): LinkRow[] {
  const ids = fixturesOf(control, show, selection);
  const all = reaches(control, show, selection);
  const raw = new Set(
    targetsOf(control).flatMap((t) => (t.type === "Channel" ? [`${t.universe}.${t.channel}`] : [])),
  );
  // @req FR-1227, FR-1230: with rows, each channel with the send of its row,
  // fanned across the fixtures of the same attribute.
  const rowOut = (r: Reach, c: ReachChannel) => {
    const sharing = all.filter((x) => x.channels.some((y) => y.function === c.function));
    const value =
      behaviourOf(control) === "ChannelValue"
        ? level
        : (shapedLevel(control, level, sharing.indexOf(r), Math.max(1, sharing.length)) *
            (c.send ?? 100)) /
          100;
    const channel = { universe: c.universe, address: c.address, function: c.function };
    return raw.has(`${c.universe}.${c.address}`)
      ? { ...channel, out: Math.round((value / 100) * 255), unit: "DMX" as const }
      : { ...channel, out: Math.round(value * 100) / 100, unit: "%" as const };
  };
  return all.map((r) => {
    // @req FR-1239: a pad or mixer shows what the fixture has on the channel now.
    if (outputRows(control)) {
      return {
        fixture: r.fixture.id,
        name: r.fixture.name,
        channels: r.channels.map((c) => {
          const offset = c.address - r.fixture.address;
          const attribute = c.address === NO_ADDRESS ? "Intensity" : r.fixture.channels[offset];
          const out = attribute ? attributeLevel(r.fixture, attribute) : 0;
          const { send: _send, ...channel } = c;
          void _send;
          return { ...channel, out: Math.round(out * 100) / 100, unit: "%" as const };
        }),
        ...(r.note ? { note: r.note } : {}),
      };
    }
    if (drivenByRows(control)) {
      return {
        fixture: r.fixture.id,
        name: r.fixture.name,
        channels: r.channels.map((c) => rowOut(r, c)),
        ...(r.routed !== undefined ? { routed: r.routed } : {}),
        ...(r.note ? { note: r.note } : {}),
      };
    }
    const index = Math.max(0, ids.indexOf(r.fixture.id));
    const value = shapedLevel(control, level, index, Math.max(1, ids.length));
    const send = fixtureSend(control, show, r.fixture.id) / 100;
    return {
      fixture: r.fixture.id,
      name: r.fixture.name,
      channels: r.channels.map((c) =>
        raw.has(`${c.universe}.${c.address}`)
          ? { ...c, out: Math.round(((value * send) / 100) * 255), unit: "DMX" as const }
          : { ...c, out: Math.round(value * send * 100) / 100, unit: "%" as const },
      ),
      ...(r.routed !== undefined ? { routed: r.routed } : {}),
      ...(r.note ? { note: r.note } : {}),
    };
  });
}

/** The position to show the table at: what devices see, 0 where nothing is known (Q-309). */
export function currentLevel(control: Control, show: State, selection: number[]): number {
  return levelOf(control, show, selection) ?? 0;
}

// ---- The connection matrix ----

export interface MatrixRow {
  page: string;
  pageIndex: number;
  index: number;
  name: string;
  kind: string;
  control: Control;
  reaches: Reach[];
  /** The effect instances the control starts or feeds (FR-917). */
  instances: InstanceRow[];
  /** Its link rows in words: target, attribute and send amount (FR-1229). */
  lines: string[];
  /** The channels it is a master of, by fixture, as "× master · Intensity" (FR-1601). */
  masters?: Map<number, string[]>;
}

/** An effect instance and what it drives on the fixtures of its group. */
export interface InstanceRow {
  name: string;
  definition: string;
  reaches: Reach[];
}

export interface Matrix {
  rows: MatrixRow[];
  fixtures: FixtureState[];
  instances: InstanceRow[];
}

const COLOUR_ATTRIBUTES: Attribute[] = [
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

/** The word of a cell for one attribute an effect instance drives. */
// @req FR-917
function effectWord(show: State, fixture: number, attribute: Attribute): string {
  if (COLOUR_ATTRIBUTES.includes(attribute)) return "Colour";
  if (attribute === "Intensity") return "Level";
  if (attribute === "Pan" || attribute === "Tilt") return "Move";
  return channelName(show, fixture, attribute);
}

/** What the instance drives on each fixture of its group, running or not. */
// @req FR-917
function instanceRow(show: State, instance: EffectInstance): InstanceRow {
  // The members of its targeted groups and of those of its group channels,
  // and its single fixtures.
  const members = (instance.targets ?? []).flatMap((t) =>
    t.type === "Fixture" ? [t.fixture] : groupMembers(show, t.group),
  );
  const reaches = [...new Set(members)].flatMap((id): Reach[] => {
    const f = show.fixtures.find((x) => x.id === id);
    if (!f) return [];
    const channels = channelsOf(f, instanceChannels(show, instance, f));
    const words = channels.map((c) => effectWord(show, id, c.function as Attribute));
    return [
      {
        fixture: f,
        channels: channels.map((c) => ({ ...c, function: channelName(show, id, c.function) })),
        word: [...new Set(words)].join(" + "),
        via: "effect",
      },
    ];
  });
  return { name: instance.name, definition: instance.definition, reaches };
}

/** Every instance, in the order of the Effects screen: by definition. */
// @req FR-917
function instanceRows(show: State): InstanceRow[] {
  const definitions = (show.effects?.definitions ?? []).map((d) => d.name);
  return [...(show.effects?.instances ?? [])]
    .sort((a, b) => definitions.indexOf(a.definition) - definitions.indexOf(b.definition))
    .map((i) => instanceRow(show, i));
}

/**
 * The instances a control starts, by itself or with the scene or clip it
 * starts, and those it feeds an input of.
 */
// @req FR-917
function instancesOfControl(show: State, control: Control): Set<string> {
  const names = new Set([
    ...effectTargets(control),
    ...fedInstances(show, control.name).map((i) => i.name),
  ]);
  // Only a button recalls a scene; a fader sets its level.
  if (control.kind !== "Button") return names;
  for (const t of targetsOf(control)) {
    if (t.type !== "Scene" && t.type !== "Row" && t.type !== "Clip") continue;
    const scene = t.type === "Scene" ? t.name : t.scene;
    const clips = show.scenes.find((s) => s.name === scene)?.clips ?? {};
    for (const [column, cell] of Object.entries(clips)) {
      if (cell?.type === "Effect" && (t.type !== "Clip" || t.column === column)) {
        names.add(cell.instance);
      }
    }
  }
  return names;
}

/** One row per control (labels excluded) of one page or all, one column per fixture (FR-435, Q-308). */
// @req FR-435
export function matrixRows(layout: Layout, show: State, page: number | "all"): Matrix {
  const rows: MatrixRow[] = [];
  // A linked control has one row, which names its pages (FR-720).
  const listed = new Set<string>();
  const instances = instanceRows(show);
  layout.pages.forEach((p, pageIndex) => {
    if (page !== "all" && page !== pageIndex) return;
    p.controls.forEach((control, index) => {
      // @req FR-907
      if (control.kind === "Label" || isDisplay(control)) return;
      if (control.linked && listed.has(control.name)) return;
      listed.add(control.name);
      const own = instancesOfControl(show, control);
      const layouts = show.layouts.some((l) => l.name === layout.name) ? show.layouts : [layout];
      rows.push({
        page: (control.linked && pageNames(layouts, control.name).join(", ")) || p.name,
        pageIndex,
        index,
        // @req FR-396
        name: shownName(control),
        kind: control.kind,
        control,
        reaches: reaches(control, show, []),
        instances: instances.filter((i) => own.has(i.name)),
        // @req FR-1229
        // @req FR-1601: and the channels it is a master of.
        lines: [
          ...rowLines(show, control),
          ...masterRows(show, { control: control.name }).map((r) => r.text),
        ],
        masters: masterFixtures(show, control.name),
      });
    });
  });
  const fixtures = [...show.fixtures].sort(
    (a, b) => a.universe - b.universe || a.address - b.address,
  );
  // Instances are on no page: under one, those its controls start or feed.
  const used = new Set(rows.flatMap((r) => r.instances));
  return {
    rows,
    fixtures,
    instances: page === "all" ? instances : instances.filter((i) => used.has(i)),
  };
}

/** The kinds of connection the matrix colours its chips by (board Connections). */
export type ChipKind =
  "Intensity" | "Colour" | "Position" | "Beam" | "Effect" | "Group channel" | "Channel";

/** The colours of the chip kinds; the legend of the matrix shows them in this order. */
export const CHIP_COLOURS: Record<ChipKind, string> = {
  Intensity: "var(--attr-intensity)",
  Colour: "var(--kind-palette)",
  Position: "var(--attr-position)",
  Beam: "var(--attr-beam)",
  Effect: "var(--kind-effect)",
  "Group channel": "var(--kind-group-channel)",
  Channel: "var(--attr-raw)",
};

const COLOUR_WORDS = ["Colour", "RGBW", "Red", "Green", "Blue", "White", "Amber", "UV", "Hue"];

/** What separates the words of a matrix cell. */
const WORDS = /, | \+ /;

/** The kind of a chip from the way the fixture is reached and its word (FR-436). */
// @req FR-436
export function chipKind(via: Reach["via"], word: string): ChipKind {
  if (via === "effect") return "Effect";
  if (via === "raw") return "Channel";
  if (via === "group channel") return "Group channel";
  const first = word.split(WORDS)[0] ?? "";
  if (first === "Anim" || first === "Effect") return "Effect";
  if (first === "Dim" || first === "Intensity") return "Intensity";
  if (first === "P/T" || first === "Pan" || first === "Tilt" || first === "Pan+Tilt") {
    return "Position";
  }
  if (COLOUR_WORDS.includes(first) || first.startsWith("Red+")) return "Colour";
  return "Beam";
}

export interface MatrixCell {
  kind: "text" | "dash" | "empty";
  text: string;
  /** What the chip of a text cell stands for, for its colour. */
  chip?: ChipKind;
}

/**
 * What a control or an effect instance drives on a fixture: its words, a
 * dash, or nothing (FR-436).
 */
// @req FR-436, FR-917
export function matrixCell(
  row: { reaches: Reach[]; instances?: InstanceRow[] },
  fixture: number,
): MatrixCell {
  const at = (r: Reach) => r.fixture.id === fixture;
  const own = row.reaches.find(at);
  const all = [
    ...(own ? [own] : []),
    ...(row.instances ?? []).flatMap((i) => i.reaches.filter(at)),
  ];
  if (all.length === 0) return { kind: "empty", text: "" };
  const words = [...new Set(all.flatMap((r) => (r.word === "" ? [] : r.word.split(WORDS))))];
  if (words.length === 0) return { kind: "dash", text: "–" };
  // @req FR-1229: a cell names the attributes of all rows, "Dim, Red".
  const text = words.join(own?.perRow ? ", " : " + ");
  return { kind: "text", text, chip: chipKind(own?.word ? own.via : "effect", text) };
}

export interface DetailChannel {
  universe: number;
  address: number;
  function: string;
}

export interface FixtureDetail {
  control: string;
  kind: string;
  page: string;
  /** The place of the control, as in its matrix row: two can show one name. */
  pageIndex: number;
  index: number;
  channels: DetailChannel[];
  note?: string;
  /** The channels the control is a master of here (FR-1601). */
  masters?: string[];
}

const NONE = "no matching channel: left alone";

/**
 * What a control drives on a fixture, itself and through its effect
 * instances; nothing where it does not reach the fixture.
 */
// @req FR-437, FR-439, FR-917
function driven(row: MatrixRow, fixture: number): DetailChannel[] | undefined {
  const all = [row, ...row.instances].flatMap((x) =>
    x.reaches.filter((r) => r.fixture.id === fixture),
  );
  if (all.length === 0) return undefined;
  const channels = new Map(all.flatMap((r) => r.channels).map((c) => [c.address, plain(c)]));
  return [...channels.values()];
}

const withNote = (channels: DetailChannel[]) =>
  channels.length > 0 ? { channels } : { channels, note: NONE };

/** What a control drives on a fixture and is a master of there; nothing where it does neither. */
// @req FR-437, FR-439, FR-1601
function onFixture(row: MatrixRow, fixture: number) {
  const channels = driven(row, fixture);
  const masters = row.masters?.get(fixture);
  if (!channels && !masters) return undefined;
  return { ...(channels ? withNote(channels) : { channels: [] }), ...(masters ? { masters } : {}) };
}

/** Every control that reaches the fixture with the channels it drives (FR-437). */
// @req FR-437
export function fixtureDetail(matrix: Matrix, fixture: number): FixtureDetail[] {
  return matrix.rows.flatMap((row) => {
    const found = onFixture(row, fixture);
    if (!found) return [];
    const { name: control, kind, page, pageIndex, index } = row;
    return [{ control, kind, page, pageIndex, index, ...found }];
  });
}

export interface InstanceDetail {
  name: string;
  definition: string;
  channels: DetailChannel[];
  note?: string;
}

/** The listed effect instances that reach the fixture, with what they drive there. */
// @req FR-917
export function fixtureInstances(matrix: Matrix, fixture: number): InstanceDetail[] {
  return matrix.instances.flatMap(({ name, definition, reaches }) => {
    const r = reaches.find((x) => x.fixture.id === fixture);
    return r ? [{ name, definition, ...withNote(r.channels.map(plain)) }] : [];
  });
}

/** The effect instances a control starts or feeds. */
// @req FR-917
export function controlInstances(row: MatrixRow): { name: string; definition: string }[] {
  return row.instances.map(({ name, definition }) => ({ name, definition }));
}

function plain(c: ReachChannel): DetailChannel {
  return { universe: c.universe, address: c.address, function: c.function };
}

export interface Conflict {
  function: string;
  address: string;
  controls: string[];
  /** "Intensity uses Highest wins: …"; empty while the rule of the channel is not known. */
  rule: string;
}

/** The channels of the fixture that more than one control drives, with the mixing rule (FR-438). */
// @req FR-438, FR-1037, FR-1480
export function conflicts(
  matrix: Matrix,
  fixture: number,
  ruleOf: (universe: number, address: number) => ChannelRule | undefined = () => undefined,
): Conflict[] {
  const byChannel = new Map<string, { channel: ReachChannel; controls: string[] }>();
  // @req FR-723: the faders of a channel value are one input, not a conflict.
  for (const row of matrix.rows.filter((r) => !isChannelRemote(r.control))) {
    const r = row.reaches.find((x) => x.fixture.id === fixture);
    for (const c of r?.channels ?? []) {
      const key = `${c.universe}.${c.address}`;
      const found = byChannel.get(key) ?? { channel: c, controls: [] };
      if (!found.controls.includes(row.name)) found.controls.push(row.name);
      byChannel.set(key, found);
    }
  }
  return [...byChannel.entries()]
    .filter(([, v]) => v.controls.length > 1)
    .map(([, v]) => {
      const rule = mixRule(ruleOf(v.channel.universe, v.channel.address));
      return {
        function: v.channel.function,
        address: reachedAddress(v.channel.universe, v.channel.address),
        controls: v.controls,
        rule: rule ? `${v.channel.function} uses ${rule.label}: ${rule.why}` : "",
      };
    });
}

export interface ControlFixture {
  fixture: string;
  address: string;
  channels: DetailChannel[];
  note?: string;
  /** The channels the control is a master of here (FR-1601). */
  masters?: string[];
}

/** The longest name a column header of the matrix shows before it is shortened. */
export const HEADER_NAME_LENGTH = 28;
const HEADER_NAME_END = 8;

/**
 * A fixture name as a column header shows it. A longer name loses its middle,
 * not its end: fixtures of one type differ in the number at the end. The
 * header's tooltip has the full name.
 */
// @req FR-435
export function headerName(name: string, max = HEADER_NAME_LENGTH): string {
  const chars = Array.from(name);
  if (chars.length <= max) return name;
  const end = Math.min(HEADER_NAME_END, Math.floor((max - 1) / 2));
  const head = chars.slice(0, max - 1 - end).join("");
  return `${head.trimEnd()}…${chars.slice(-end).join("").trimStart()}`;
}

/** The address range of a fixture, e.g. "1.10–14". */
export function addressRange(f: FixtureState): string {
  const last = f.address + Math.max(0, f.channels.length - 1);
  return addressText(f.universe, f.address, last);
}

/** Every fixture a control reaches or is a master of, with the channels there (FR-439). */
// @req FR-439, FR-1601
export function controlDetail(row: MatrixRow, matrix: Matrix): ControlFixture[] {
  const fixtures = new Map(
    [row, ...row.instances].flatMap((x) => x.reaches.map((r) => [r.fixture.id, r.fixture])),
  );
  for (const f of matrix.fixtures) if (row.masters?.has(f.id)) fixtures.set(f.id, f);
  return [...fixtures.values()].map((f) => ({
    fixture: f.name,
    address: addressRange(f),
    ...(onFixture(row, f.id) ?? withNote([])),
  }));
}
