// How the Signal flow screen words and colours a report as the rows of the
// prototype board Flow: source chips, the mixing rule, processing chips,
// master chips and the DMX output (ADR-0060, ADR-0093). The engine mixes;
// this module only arranges.
import { percentText } from "./format";
import { VIRTUAL } from "./fixtureattributes";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowMaster } from "../protocol/FlowMaster";
import type { SourceKind } from "../protocol/SourceKind";
import type { State } from "../protocol/State";
import { isVirtual, processingLabel } from "./mixing";

/** The colour of a kind of source (the legend of the board). */
// @req FR-374
export const SOURCE_COLOURS = {
  scene: "var(--kind-scene)",
  control: "var(--kind-control)",
  effect: "var(--kind-effect)",
  hand: "var(--kind-hand)",
  processing: "var(--kind-processing)",
  groupChannel: "var(--kind-group-channel)",
} as const;

// @req FR-1104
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
    // @req FR-1584
    case "GroupFader":
      return "var(--kind-group-channel)";
    default:
      return SOURCE_COLOURS.control;
  }
}

/** What each sub-view shows, for the ? popover of the view bar. */
// @req FR-1104
// @req FR-1479, FR-1471
export const FLOW_DESCRIPTION = {
  fixture:
    "Every fixture channel with its sources in priority order (drag to change) and its mix " +
    "rule. Set by hand always wins. M on a fixture mutes its light, S solos it; M on a source row " +
    "takes that source out of the mix.",
  control:
    "Each card lists the output channels a control, scene or effect is connected to, " +
    "with whether it drives each now. A row opens to all sources of that channel.",
};

/** The line under the title: the group and address of the fixture, or what By control shows. */
// @req FR-374
export function flowSubtitle(
  show: State,
  by: "fixture" | "control",
  fixture: number | null,
  kind?: string,
): string {
  if (by === "control") {
    const picked = kind === "effect" ? "this effect" : "this control";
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
      return { label: "–", hint: "" };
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
// @req FR-374
export function flowSourceChips(
  channel: FlowChannel,
  only: string | null,
  nameOf: (source: FlowChannel["sources"][number]) => string = (s) => s.name,
): SourceChip[] {
  const winner = channel.sources.find((s) => s.counts);
  const list = only ? channel.sources.filter((s) => s.name === only) : channel.sources;
  if (list.length === 0 && !only) {
    return [
      { name: "nothing sends", via: "", colour: "var(--line-strong)", level: 0, winner: false },
    ];
  }
  const winnerName =
    winner?.kind === "GroupFader"
      ? `${winner.group} › ${winner.channel}`
      : winner?.name || "set by hand";
  return list.map((s) => {
    const base =
      s.kind === "GroupFader"
        ? `${s.group} › ${s.channel}`
        : s.kind === "ByHand"
          ? "Set by hand"
          : s.kind === "Scene"
            ? `${s.kind} ${s.name}`
            : nameOf(s);
    const overruled = only && !s.counts && winner ? ` · overruled by ${winnerName}` : "";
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
// @req FR-1585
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
      border: "var(--kind-group-line)",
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
        fg: "var(--accent-bright)",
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

const AMBER_CHIP = { bg: "var(--warn)", fg: "var(--warn-ink)" };
const GREY_CHIP = { bg: "var(--surface-2)", fg: "var(--muted)" };

/** The master chips of a channel: muted, not soloed, solo, connected masters, grand master, blackout. */
// @req FR-1585
export function flowMasters(channel: FlowChannel): MasterChip[] {
  return channel.masters.map((m: FlowMaster): MasterChip => {
    switch (m.kind) {
      case "Input":
        return {
          name: `${m.name} ${percentText(m.percent)}`,
          ...(!m.off && m.percent < 100 ? AMBER_CHIP : GREY_CHIP),
        };
      case "Muted":
        return { name: "Muted", ...AMBER_CHIP };
      case "NotSoloed":
        return { name: "Not soloed", ...AMBER_CHIP };
      case "Solo":
        return { name: "Solo", bg: "var(--accent-bg)", fg: "var(--accent-text)" };
      case "GrandMaster":
        return {
          name: `Grand master ${percentText(m.percent)}`,
          ...(m.percent < 100 ? AMBER_CHIP : GREY_CHIP),
        };
      // @req FR-1608
      case "Intensity":
        return {
          name: `Intensity ${percentText(m.percent)}`,
          ...(m.percent < 100 ? AMBER_CHIP : GREY_CHIP),
        };
      case "Blackout":
        return { name: "Blackout", bg: "var(--blackout-on)", fg: "var(--white)" };
      case "Flash":
        return { name: "Flash", bg: "var(--accent-bg)", fg: "var(--accent-text)" };
      case "Locate":
        return { name: "Locate", bg: "var(--warn)", fg: "var(--warn-ink)" };
      case "Frozen":
        return { name: "Frozen", bg: "var(--accent-bg)", fg: "var(--accent-text)" };
    }
  });
}

const METER_COLOURS: Record<string, string> = {
  Red: "var(--attr-red)",
  Green: "var(--attr-green)",
  Blue: "var(--attr-blue)",
  Amber: "var(--attr-amber)",
  White: "var(--attr-white)",
};

/** What a channel sends: whole percent of full, and the DMX value, coarse and fine. */
// @req FR-1400, FR-1403
export function outputText(dmx: number[]): { percent: number; dmx: string } {
  const [coarse = 0, fine] = dmx;
  const share = fine === undefined ? coarse / 255 : (coarse * 256 + fine) / 65535;
  return { percent: Math.round(share * 100), dmx: dmx.length > 0 ? dmx.join("/") : "0" };
}

/** The output of a channel: address, percent, DMX value, meter height and colour. */
// @req FR-377, NFR-044, FR-1400, FR-1401
export function flowOutput(channel: FlowChannel): {
  address: string;
  value: string;
  dmx: string;
  meter: number;
  colour: string;
  wide: boolean;
} {
  // @req FR-1608: it sends nothing by itself, so there is no DMX value.
  if (isVirtual(channel)) {
    const level = Math.round(channel.virtual_output ?? 0);
    return {
      address: VIRTUAL,
      value: `${level}%`,
      dmx: "",
      meter: level,
      colour: METER_COLOURS[channel.attribute] ?? "var(--muted)",
      wide: false,
    };
  }
  const wide = channel.addresses.length > 1;
  const [a0, a1] = channel.addresses;
  const address = `U${channel.universe} · ${a0 ?? ""}${wide ? `+${a1}` : ""}`;
  const colour = METER_COLOURS[channel.attribute] ?? "var(--muted)";
  const out = outputText(channel.dmx.slice(0, wide ? 2 : 1));
  return { address, value: `${out.percent}%`, dmx: out.dmx, meter: out.percent, colour, wide };
}
