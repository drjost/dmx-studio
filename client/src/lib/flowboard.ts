// How the Signal flow screen words and colours a report as the rows of the
// prototype board Flow: source chips, the mixing rule, processing chips,
// master chips and the DMX output (ADR-0060, ADR-0093). The engine mixes;
// this module only arranges.
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowMaster } from "../protocol/FlowMaster";
import type { SourceKind } from "../protocol/SourceKind";
import type { State } from "../protocol/State";
import { processingLabel } from "./mixing";

/** The colour of a kind of source (the legend of the board). */
// @req FR-374
export const SOURCE_COLOURS = {
  scene: "#e8a33d",
  control: "#8ab8ff",
  effect: "#3fb8af",
  hand: "#f5c26b",
  processing: "#4c6a96",
  groupChannel: "#7fd8a8",
} as const;

export const FLOW_LEGEND: { name: string; colour: string }[] = [
  { name: "Scene", colour: SOURCE_COLOURS.scene },
  { name: "Control", colour: SOURCE_COLOURS.control },
  { name: "Effect", colour: SOURCE_COLOURS.effect },
  { name: "By hand", colour: SOURCE_COLOURS.hand },
  { name: "Processing", colour: SOURCE_COLOURS.processing },
];

/** The colour of the square of a source. */
// @req FR-374
export function kindColour(kind: SourceKind): string {
  switch (kind) {
    case "Scene":
      return SOURCE_COLOURS.scene;
    case "Effect":
      return SOURCE_COLOURS.effect;
    case "ByHand":
    case "Programmer":
      return SOURCE_COLOURS.hand;
    default:
      return SOURCE_COLOURS.control;
  }
}

/** The title: the fixture or the control that is traced (FR-641). */
// @req FR-641
export function flowTitle(
  show: State,
  by: "fixture" | "control",
  fixture: number | null,
  control: string | null,
): string {
  const name =
    by === "fixture" ? (show.fixtures.find((f) => f.id === fixture)?.name ?? "") : (control ?? "");
  return `Signal flow · ${name}`;
}

/** The hint on how to pick, and on mute and solo (FR-641). */
// @req FR-641
export function flowHint(by: "fixture" | "control"): string {
  return by === "fixture"
    ? "Pick a fixture to see where each of its values comes from. M mutes a fixture, S solos it."
    : "Pick a control or an effect instance to see every channel it reaches and whether it counts there.";
}

/** The five column headings over the rows (FR-641). */
// @req FR-641
export function flowColumns(by: "fixture" | "control", kind?: string): string[] {
  const picked = kind === "effect" ? "THIS EFFECT" : "THIS CONTROL";
  return by === "fixture"
    ? ["SOURCES", "MIX", "PROCESSING", "MASTERS", "DMX OUTPUT"]
    : [picked, "MIX", "GROUP CHANNEL · PROCESSING", "MASTERS", "FIXTURE CHANNEL"];
}

/** The line under the title: the group and address of the fixture, or what By control shows. */
// @req FR-374, FR-378
export function flowSubtitle(
  show: State,
  by: "fixture" | "control",
  fixture: number | null,
  kind?: string,
): string {
  if (by === "control") {
    const picked = kind === "effect" ? "this effect instance" : "this control";
    return `Where ${picked} sends its value, and whether it counts on each channel`;
  }
  const f = show.fixtures.find((x) => x.id === fixture);
  if (!f) return "";
  const group = show.groups.find((g) => g.fixtures.includes(f.id));
  const where = group ? `Group ${group.name} · address ${f.address}` : `Address ${f.address}`;
  return `${where} · every value and the rule that decides it`;
}

/** The rule box of a row: its name and a hint. */
// @req FR-375
export function flowRule(channel: FlowChannel): { label: string; hint: string } {
  switch (channel.rule) {
    case "ByHand":
      return { label: "BY HAND", hint: "set by hand wins over everything" };
    case "Highest":
      return { label: "HTP", hint: "highest value wins" };
    case "Latest":
      return { label: "LTP", hint: "latest change wins" };
    // @req FR-1035, FR-1036
    case "Top":
      return { label: "TOP", hint: "highest row wins" };
    case "Lowest":
      return { label: "LOWEST", hint: "lowest value wins" };
    case "Add":
      return { label: "ADD", hint: "all values added up" };
    case "Average":
      return { label: "AVERAGE", hint: "the average of all values" };
    case "OneSource":
      return { label: "ONE SOURCE", hint: "" };
    case "Nothing":
      return { label: "—", hint: "" };
  }
}

/** A source chip: colour square, name, route, bar and value. */
export interface SourceChip {
  name: string;
  via: string;
  colour: string;
  level: number;
  winner: boolean;
  /** An input that sends nothing at the moment (FR-715). */
  idle?: boolean;
  /** An input that changes the value without giving one. */
  noValue?: boolean;
  /** An effect instance that acts on the mixed value (FR-816, FR-839). */
  afterMix?: boolean;
}

/**
 * The source chips of a channel. For "By control" (`only` is the control)
 * just that control, marked "overruled by …" where it does not count.
 */
// @req FR-374, FR-378
export function flowSourceChips(
  channel: FlowChannel,
  only: string | null,
  nameOf: (source: FlowChannel["sources"][number]) => string = (s) => s.name,
): SourceChip[] {
  const winner = channel.sources.find((s) => s.counts);
  const list = only ? channel.sources.filter((s) => s.name === only) : channel.sources;
  if (list.length === 0 && !only) {
    return [{ name: "nothing sends", via: "", colour: "#3a414c", level: 0, winner: false }];
  }
  return list.map((s) => {
    const base =
      s.kind === "ByHand"
        ? "Set by hand"
        : s.kind === "Scene" || s.kind === "Fader"
          ? `${s.kind} ${s.name}`
          : nameOf(s);
    const overruled =
      only && !s.counts && winner ? ` · overruled by ${winner.name || "set by hand"}` : "";
    return {
      name: base + overruled,
      via: s.group && s.channel ? `→ ${s.group} · ${s.channel}` : "",
      colour: kindColour(s.kind),
      level: Math.round(s.level),
      winner: s.counts,
    };
  });
}

/** A processing chip: a dashed box with a name and a hint. */
export interface ChainChip {
  name: string;
  title: string;
  border: string;
  fg: string;
}

/**
 * The chips of the processing column: limit, curve, smooth of the group
 * channel; for "By control" the group channel first (`direct` without one).
 */
// @req FR-376
export function flowChain(
  channel: FlowChannel,
  withGroupChannel: boolean,
  shownAs: (group: string, channel: string) => string = (_, name) => name,
): ChainChip[] {
  const chips: ChainChip[] = [];
  const winner = channel.sources.find((s) => s.counts) ?? channel.sources[0];
  if (withGroupChannel) {
    const via =
      winner?.group && winner.channel
        ? `${winner.group} · ${shownAs(winner.group, winner.channel)}`
        : "direct";
    chips.push({
      name: via,
      title: "Group channel",
      border: "#2c5a55",
      fg: SOURCE_COLOURS.groupChannel,
    });
  }
  if (channel.processing) {
    const label = processingLabel(channel.processing.processing);
    for (const part of label ? label.split(" · ") : []) {
      chips.push({
        name: part,
        title: `Group channel ${channel.processing.group} › ${shownAs(channel.processing.group, channel.processing.channel)}`,
        border: SOURCE_COLOURS.processing,
        fg: "#b8d4ff",
      });
    }
  }
  return chips;
}

/** A master chip with its colours. */
export interface MasterChip {
  name: string;
  bg: string;
  fg: string;
}

const AMBER_CHIP = { bg: "#3a2a10", fg: "#f5c26b" };
const GREY_CHIP = { bg: "#161a20", fg: "#a0a8b4" };

/** The master chips of a channel: mute, solo, group and grand master, blackout. */
// @req FR-376
export function flowMasters(channel: FlowChannel): MasterChip[] {
  return channel.masters
    .filter((m) => m.kind !== "GroupMaster" || m.percent < 100)
    .map((m: FlowMaster): MasterChip => {
      switch (m.kind) {
        case "Muted":
          return { name: "Muted", ...AMBER_CHIP };
        case "NotSoloed":
          return { name: "Not soloed", ...AMBER_CHIP };
        case "Solo":
          return { name: "Solo", bg: "#1c2b44", fg: "#8ab8ff" };
        case "GroupMaster":
          return {
            name: `${m.group} ${Math.round(m.percent)} %`,
            ...(m.percent < 100 ? { bg: "#2a2010", fg: "#f5a524" } : GREY_CHIP),
          };
        case "GrandMaster":
          return {
            name: `GM ${Math.round(m.percent)} %`,
            ...(m.percent < 100 ? { bg: "#2a2010", fg: "#f5a524" } : GREY_CHIP),
          };
        case "Blackout":
          return { name: "Blackout", bg: "#3a1515", fg: "#ff8a80" };
        case "Flash":
          return { name: "Flash", bg: "#1c2b44", fg: "#8ab8ff" };
        case "Locate":
          return { name: "Locate", bg: "#1c2b44", fg: "#8ab8ff" };
        case "Frozen":
          return { name: "Frozen", bg: "#1c2b44", fg: "#8ab8ff" };
      }
    });
}

const METER_COLOURS: Record<string, string> = {
  Red: "#ff453a",
  Green: "#32d74b",
  Blue: "#2f8cff",
  Amber: "#ff9f0a",
  White: "#f2f2f7",
};

/** The DMX output of a channel: address, value, meter height in percent and colour. */
// @req FR-377, NFR-044
export function flowOutput(channel: FlowChannel): {
  address: string;
  value: string;
  meter: number;
  colour: string;
  wide: boolean;
} {
  const wide = channel.addresses.length > 1;
  const [a0, a1] = channel.addresses;
  const [v0, v1] = channel.dmx;
  const address = `U${channel.universe} · ${a0 ?? ""}${wide ? `+${a1}` : ""}`;
  const colour = METER_COLOURS[channel.attribute] ?? "#f5a524";
  if (wide) {
    const pct = Math.round((((v0 ?? 0) * 256 + (v1 ?? 0)) / 65535) * 100);
    return { address, value: `${pct}%`, meter: pct, colour, wide };
  }
  return {
    address,
    value: String(v0 ?? 0),
    meter: Math.round(((v0 ?? 0) / 255) * 100),
    colour,
    wide,
  };
}
