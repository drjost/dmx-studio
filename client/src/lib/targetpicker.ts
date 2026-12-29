// The target picker: a tree of groups, fixtures and their channels to link a
// control to (FR-410). Reused by the linking screens (FR-414 to FR-439).
import { addressText } from "./format";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { COLOUR_CHANNEL, hasGroupColour } from "./groupcolour";

export interface PickerEntry {
  /** Unique key of the entry in the tree. */
  key: string;
  link: Link;
  label: string;
  /** Second line, e.g. the DMX address. */
  detail: string;
  /** Further text the search matches, such as "1.5". */
  find?: string;
  /** 0 for groups and fixtures, 1 for the channels of a fixture. */
  depth: number;
  section: "Groups" | "Fixtures";
}

/** The key of a link, the same for equal targets. */
export function linkKey(link: Link): string {
  switch (link.type) {
    case "Group":
      return `group:${link.name}`;
    case "Fixture":
      return `fixture:${link.fixture}`;
    case "Channel":
      return `channel:${link.universe}.${link.channel}`;
    case "GroupChannel":
      return `groupchannel:${link.group}/${link.channel}`;
    default:
      return JSON.stringify({ ...link, animation: undefined });
  }
}

/** Every group, every fixture and every channel of each fixture, in this order (FR-410). */
// @req FR-410
export function pickerEntries(show: State): PickerEntry[] {
  const entries: PickerEntry[] = show.groups.flatMap((g): PickerEntry[] => [
    {
      key: `group:${g.name}`,
      link: { type: "Group", name: g.name },
      label: g.name,
      detail: `${g.fixtures.length} fixture${g.fixtures.length === 1 ? "" : "s"}`,
      depth: 0,
      section: "Groups",
    },
    ...(show.group_channels?.find((c) => c.group === g.name)?.channels ?? []).map(
      (c): PickerEntry => ({
        key: `groupchannel:${g.name}/${c.name}`,
        link: { type: "GroupChannel", group: g.name, channel: c.name },
        label: `${g.name} · ${c.label ?? c.name}`,
        detail: "group channel",
        depth: 1,
        section: "Groups",
      }),
    ),
  ]);
  const fixtures = [...show.fixtures].sort(
    (a, b) => a.universe - b.universe || a.address - b.address,
  );
  for (const f of fixtures) {
    entries.push({
      key: `fixture:${f.id}`,
      link: { type: "Fixture", fixture: f.id },
      label: f.name,
      detail: `${f.type_name} · ${addressText(f.universe, f.address)}`,
      find: `${f.universe}.${f.address}`,
      depth: 0,
      section: "Fixtures",
    });
    f.channels.forEach((attribute, i) => {
      const channel = f.address + i;
      entries.push({
        key: `channel:${f.universe}.${channel}`,
        link: { type: "Channel", universe: f.universe, channel },
        // @req FR-714
        label: `${f.name} · ${channelName(show, f.id, attribute)}`,
        detail: addressText(f.universe, channel),
        find: `${f.universe}.${channel}`,
        depth: 1,
        section: "Fixtures",
      });
    });
  }
  return entries;
}

/** The entries whose label or detail contains `query` (case ignored), with the fixture of each matching channel. */
// @req FR-410
export function searchEntries(entries: PickerEntry[], query: string): PickerEntry[] {
  const q = query.trim().toLowerCase();
  if (q === "") return entries;
  const hit = (e: PickerEntry) =>
    [e.label, e.detail, e.find ?? ""].some((text) => text.toLowerCase().includes(q));
  const keep = new Set<string>();
  let parent: PickerEntry | undefined;
  for (const e of entries) {
    if (e.depth === 0) parent = e;
    if (hit(e)) {
      keep.add(e.key);
      if (e.depth === 1 && parent) keep.add(parent.key);
    }
  }
  return entries.filter((e) => keep.has(e.key));
}

/**
 * Whether an entry is already covered by a chosen target: a fixture of a
 * chosen group, a channel of a chosen or covered fixture. Covered entries are
 * shown greyed and cannot be chosen.
 */
// @req FR-410
export function isCovered(entry: PickerEntry, chosen: Link[], show: State): boolean {
  const inChosenGroup = (id: number) =>
    chosen.some(
      (l) =>
        l.type === "Group" && show.groups.find((g) => g.name === l.name)?.fixtures.includes(id),
    );
  if (entry.link.type === "Fixture") return inChosenGroup(entry.link.fixture);
  if (entry.link.type === "GroupChannel") {
    const group = entry.link.group;
    return chosen.some((l) => l.type === "Group" && l.name === group);
  }
  if (entry.link.type === "Channel") {
    const { universe, channel } = entry.link;
    const fixture = show.fixtures.find(
      (f) =>
        f.universe === universe && channel >= f.address && channel < f.address + f.channels.length,
    );
    if (!fixture) return false;
    return (
      chosen.some((l) => l.type === "Fixture" && l.fixture === fixture.id) ||
      inChosenGroup(fixture.id)
    );
  }
  return false;
}

/** The chosen targets with `link` added, or removed if it was chosen (multi-select). */
// @req FR-410
export function toggleTarget(chosen: Link[], link: Link): Link[] {
  const key = linkKey(link);
  return chosen.some((l) => linkKey(l) === key)
    ? chosen.filter((l) => linkKey(l) !== key)
    : [...chosen, link];
}

// ---- The tree of the target picker (FR-426 to FR-434, NFR-048, NFR-049) ----

export type NodeKind = "group" | "groupchannel" | "fixture" | "channel" | "effect";

/** A node of the tree of groups, fixtures and channels. */
export interface TreeNode {
  /** The key of the target; the same fixture under two groups has the same key. */
  key: string;
  link: Link;
  kind: NodeKind;
  label: string;
  detail: string;
  children: TreeNode[];
  /** What the search looks in, in lower case. */
  text: string;
}

export interface TreeSection {
  title: "Groups" | "Not in a group" | "Everything" | "Effects";
  nodes: TreeNode[];
}

function node(
  key: string,
  link: Link,
  kind: NodeKind,
  label: string,
  detail: string,
  extra: string,
  children: TreeNode[] = [],
): TreeNode {
  return {
    key,
    link,
    kind,
    label,
    detail,
    children,
    text: `${label} ${detail} ${extra}`.toLowerCase(),
  };
}

function fixtureNode(show: State, f: State["fixtures"][number]): TreeNode {
  const last = f.address + Math.max(0, f.channels.length - 1);
  const range = addressText(f.universe, f.address, last);
  return node(
    `fixture:${f.id}`,
    { type: "Fixture", fixture: f.id },
    "fixture",
    f.name,
    `${f.type_name} · ${range}`,
    `${f.mode} ${f.universe}.${f.address}`,
    f.channels.map((attribute, i) => {
      // @req FR-714
      const name = channelName(show, f.id, attribute);
      return node(
        `channel:${f.universe}.${f.address + i}`,
        { type: "Channel", universe: f.universe, channel: f.address + i },
        "channel",
        `${f.name} · ${name}`,
        `${addressText(f.universe, f.address + i)} · ${name}`,
        `${f.type_name} channel ${f.universe}.${f.address + i}`,
      );
    }),
  );
}

/**
 * The tree: every group with its group channels and fixtures, the fixtures in
 * no group, and the group "All" under "Everything" (FR-427, Q-307).
 */
// @req FR-427
export function buildTree(show: State, colour = false): TreeSection[] {
  const byId = new Map(show.fixtures.map((f) => [f.id, f]));
  const fixtureNodes = new Map<number, TreeNode>();
  const nodeOf = (id: number) => {
    const f = byId.get(id);
    if (!f) return undefined;
    let n = fixtureNodes.get(id);
    if (!n) {
      n = fixtureNode(show, f);
      fixtureNodes.set(id, n);
    }
    return n;
  };
  const groupNode = (g: State["groups"][number]) =>
    node(
      `group:${g.name}`,
      { type: "Group", name: g.name },
      "group",
      g.name,
      `${g.fixtures.length} fixture${g.fixtures.length === 1 ? "" : "s"}`,
      "group",
      [
        // The colour of the group, for a colour picker only (FR-726).
        ...(colour && hasGroupColour(show, g.name)
          ? [
              node(
                `groupchannel:${g.name}/${COLOUR_CHANNEL}`,
                { type: "GroupChannel", group: g.name, channel: COLOUR_CHANNEL },
                "groupchannel",
                `${g.name} · ${COLOUR_CHANNEL}`,
                "group channel",
                "red green blue",
              ),
            ]
          : []),
        ...(show.group_channels?.find((c) => c.group === g.name)?.channels ?? []).map((c) =>
          node(
            `groupchannel:${g.name}/${c.name}`,
            { type: "GroupChannel", group: g.name, channel: c.name },
            "groupchannel",
            `${g.name} · ${c.label ?? c.name}`,
            "group channel",
            c.attribute ?? "",
          ),
        ),
        ...g.fixtures.flatMap((id) => {
          const n = nodeOf(id);
          return n ? [n] : [];
        }),
      ],
    );
  const everything = show.groups.find((g) => g.name === "All");
  const sections: TreeSection[] = [
    { title: "Groups", nodes: show.groups.filter((g) => g.name !== "All").map(groupNode) },
  ];
  const grouped = new Set(show.groups.filter((g) => g.name !== "All").flatMap((g) => g.fixtures));
  const rest = [...show.fixtures]
    .filter((f) => !grouped.has(f.id))
    .sort((a, b) => a.universe - b.universe || a.address - b.address)
    .flatMap((f) => {
      const n = nodeOf(f.id);
      return n ? [n] : [];
    });
  if (rest.length > 0) sections.push({ title: "Not in a group", nodes: rest });
  if (everything) sections.push({ title: "Everything", nodes: [groupNode(everything)] });
  return sections.filter((s) => s.nodes.length > 0);
}

/** The effect instances of the show, for the list "Effects" (FR-1235). */
// @req FR-1235
export function buildEffectTree(show: State): TreeSection[] {
  const nodes = (show.effects?.instances ?? []).map((i) =>
    node(
      linkKey({ type: "Effect", name: i.name }),
      { type: "Effect", name: i.name },
      "effect",
      i.name,
      i.definition,
      "effect",
    ),
  );
  return nodes.length > 0 ? [{ title: "Effects", nodes }] : [];
}

/** A visible row: a node with its path and depth. */
export interface TreeRow {
  path: string;
  depth: number;
  node: TreeNode;
}

function filterNodes(nodes: TreeNode[], q: string): TreeNode[] {
  return nodes.flatMap((n): TreeNode[] => {
    if (n.text.includes(q)) {
      const kids = filterNodes(n.children, q);
      return [{ ...n, children: kids }];
    }
    const kids = filterNodes(n.children, q);
    return kids.length > 0 ? [{ ...n, children: kids }] : [];
  });
}

/**
 * Only the entries whose name, type, function, kind or address contains
 * `query` (case ignored) and everything above them (FR-428).
 */
// @req FR-428, NFR-048
export function filterTree(sections: TreeSection[], query: string): TreeSection[] {
  const q = query.trim().toLowerCase();
  if (q === "") return sections;
  return sections
    .map((s) => ({ ...s, nodes: filterNodes(s.nodes, q) }))
    .filter((s) => s.nodes.length > 0);
}

function walk(
  sections: TreeSection[],
  visit: (n: TreeNode, path: string, depth: number, ancestors: string[]) => void,
) {
  const go = (n: TreeNode, parent: string, depth: number, ancestors: string[]) => {
    const path = `${parent}/${n.key}`;
    visit(n, path, depth, ancestors);
    for (const c of n.children) go(c, path, depth + 1, [...ancestors, path]);
  };
  for (const s of sections) for (const n of s.nodes) go(n, s.title, 0, []);
}

/** Every branch open (FR-430). */
// @req FR-430
export function openAll(sections: TreeSection[]): Set<string> {
  const open = new Set<string>();
  walk(sections, (n, path) => {
    if (n.children.length > 0) open.add(path);
  });
  return open;
}

/** The rows shown with the branches in `open` opened. */
export function visibleRows(sections: TreeSection[], open: Set<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const go = (n: TreeNode, parent: string, depth: number) => {
    const path = `${parent}/${n.key}`;
    rows.push({ path, depth, node: n });
    if (open.has(path)) for (const c of n.children) go(c, path, depth + 1);
  };
  for (const s of sections) for (const n of s.nodes) go(n, s.title, 0);
  return rows;
}

/** The branches above the chosen targets, opened when the picker opens (FR-426). */
// @req FR-426
export function expandedFor(sections: TreeSection[], chosen: Link[]): Set<string> {
  const keys = new Set(chosen.map(linkKey));
  const open = new Set<string>();
  walk(sections, (n, _path, _depth, ancestors) => {
    if (keys.has(n.key)) for (const a of ancestors) open.add(a);
  });
  return open;
}

export type PickerTab = "Tree" | "Groups" | "Group channels" | "Fixtures" | "Channels";
export const PICKER_TABS: PickerTab[] = [
  "Tree",
  "Groups",
  "Group channels",
  "Fixtures",
  "Channels",
];

const KIND_OF: Record<Exclude<PickerTab, "Tree">, NodeKind> = {
  Groups: "group",
  "Group channels": "groupchannel",
  Fixtures: "fixture",
  Channels: "channel",
};

/** A flat entry of one type. */
export interface FlatEntry {
  key: string;
  link: Link;
  label: string;
  detail: string;
}

/** The entries of one type, once each, those the search leaves (FR-429). */
// @req FR-429
export function flatEntries(
  show: State,
  tab: Exclude<PickerTab, "Tree">,
  query: string,
  tree: TreeSection[] = buildTree(show),
): FlatEntry[] {
  const q = query.trim().toLowerCase();
  const seen = new Set<string>();
  const out: FlatEntry[] = [];
  const all: TreeSection[] = [...tree];
  const everything = show.groups.find((g) => g.name === "All");
  void everything;
  walk(all, (n) => {
    if (n.kind !== KIND_OF[tab] || seen.has(n.key)) return;
    if (q !== "" && !n.text.includes(q)) return;
    seen.add(n.key);
    out.push({ key: n.key, link: n.link, label: n.label, detail: n.detail });
  });
  if (tab === "Fixtures" || tab === "Channels") {
    const order = (e: FlatEntry) => {
      const f =
        e.link.type === "Fixture"
          ? show.fixtures.find((x) => x.id === (e.link as { fixture: number }).fixture)
          : undefined;
      return f ? f.universe * 1000 + f.address : 0;
    };
    if (tab === "Fixtures") out.sort((a, b) => order(a) - order(b));
  }
  return out;
}

/** The number of entries of each type, shown on the tabs (FR-429). */
export function tabCounts(show: State, colour = false): Record<Exclude<PickerTab, "Tree">, number> {
  const colours = colour ? show.groups.filter((g) => hasGroupColour(show, g.name)).length : 0;
  const channels = show.fixtures.reduce((n, f) => n + f.channels.length, 0);
  return {
    Groups: show.groups.length,
    "Group channels":
      (show.group_channels ?? []).reduce((n, g) => n + g.channels.length, 0) + colours,
    Fixtures: show.fixtures.length,
    Channels: channels,
  };
}

/** The name of the ticked entry that includes `link`, if any: a group for its fixtures, a fixture or group for its channels (FR-432). */
// @req FR-432
export function coveredBy(link: Link, chosen: Link[], show: State): string | undefined {
  const groupOf = (id: number) =>
    chosen.find(
      (l) =>
        l.type === "Group" && show.groups.find((g) => g.name === l.name)?.fixtures.includes(id),
    );
  if (link.type === "Fixture") {
    const g = groupOf(link.fixture);
    return g?.type === "Group" ? g.name : undefined;
  }
  if (link.type === "GroupChannel") {
    return chosen.find((l) => l.type === "Group" && l.name === link.group)?.type === "Group"
      ? link.group
      : undefined;
  }
  if (link.type === "Channel") {
    const f = show.fixtures.find(
      (x) =>
        x.universe === link.universe &&
        link.channel >= x.address &&
        link.channel < x.address + x.channels.length,
    );
    if (!f) return undefined;
    if (chosen.some((l) => l.type === "Fixture" && l.fixture === f.id)) return f.name;
    return coveredBy({ type: "Fixture", fixture: f.id }, chosen, show);
  }
  return undefined;
}

/** `chosen` with every entry in `shown` that is not included yet and not chosen added (FR-429). */
// @req FR-429
export function tickAll(chosen: Link[], shown: FlatEntry[], show: State): Link[] {
  let next = [...chosen];
  for (const e of shown) {
    if (next.some((l) => linkKey(l) === e.key)) continue;
    if (coveredBy(e.link, next, show) !== undefined) continue;
    next = [...next, e.link];
  }
  return next;
}

export interface Summary {
  groups: number;
  groupChannels: number;
  fixtures: number;
  channels: number;
  /** Entries a ticked group or fixture includes. */
  included: number;
  text: string;
}

/** The counts shown in the footer (FR-431). */
// @req FR-431
export function summaryOf(chosen: Link[], show: State): Summary {
  const count = (type: Link["type"]) => chosen.filter((l) => l.type === type).length;
  const groups = count("Group");
  const groupChannels = count("GroupChannel");
  const fixtures = count("Fixture");
  const channels = count("Channel");
  // @req FR-1235: the picker of effects ticks effects only.
  const effects = count("Effect");
  if (effects > 0) {
    const text = `${effects} effect${effects === 1 ? "" : "s"} ticked`;
    return { groups, groupChannels, fixtures, channels, included: 0, text };
  }
  const members = new Set<number>();
  for (const l of chosen) {
    if (l.type === "Group")
      show.groups.find((g) => g.name === l.name)?.fixtures.forEach((id) => members.add(id));
    if (l.type === "Fixture") members.add(l.fixture);
  }
  let included = 0;
  for (const id of members) {
    const f = show.fixtures.find((x) => x.id === id);
    if (!f) continue;
    if (coveredBy({ type: "Fixture", fixture: id }, chosen, show) !== undefined) included += 1;
    included += f.channels.length;
  }
  included += chosen.filter(
    (l) =>
      (l.type === "Channel" || l.type === "GroupChannel") &&
      coveredBy(l, chosen, show) !== undefined,
  ).length;
  if (chosen.length === 0) {
    return {
      groups,
      groupChannels,
      fixtures,
      channels,
      included: 0,
      text: "Nothing ticked: the control will operate nothing",
    };
  }
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  const parts = [
    ...(groups > 0 ? [plural(groups, "group")] : []),
    ...(groupChannels > 0 ? [plural(groupChannels, "group channel")] : []),
    ...(fixtures > 0 ? [plural(fixtures, "fixture")] : []),
    ...(channels > 0 ? [plural(channels, "channel")] : []),
  ];
  return {
    groups,
    groupChannels,
    fixtures,
    channels,
    included,
    text: `${parts.join(", ")} ticked${included > 0 ? ` · ${included} included` : ""}`,
  };
}

/** The targets Apply makes: the ticked entries no other ticked entry includes (FR-433). */
// @req FR-433
export function applyTargets(chosen: Link[], show: State): Link[] {
  return chosen.filter(
    (l, i) =>
      coveredBy(
        l,
        chosen.filter((_, j) => j !== i),
        show,
      ) === undefined,
  );
}

/** What a key does in the tree (NFR-049): move focus, open or close a branch, tick. */
export type TreeAction =
  { focus: string } | { open: string } | { close: string } | { tick: string };

/** The action of `key` with the focus on `path`, as in the WAI-ARIA tree pattern (NFR-049). */
// @req NFR-049
export function navigate(
  rows: TreeRow[],
  open: Set<string>,
  path: string,
  key: string,
): TreeAction | Record<string, never> {
  const at = rows.findIndex((r) => r.path === path);
  const row = rows[at];
  if (!row) return {};
  const pathAt = (i: number) => rows[Math.min(rows.length - 1, Math.max(0, i))]?.path ?? path;
  switch (key) {
    case "ArrowDown":
      return { focus: pathAt(at + 1) };
    case "ArrowUp":
      return { focus: pathAt(at - 1) };
    case "Home":
      return { focus: pathAt(0) };
    case "End":
      return { focus: pathAt(rows.length - 1) };
    case "ArrowRight":
      if (row.node.children.length === 0) return {};
      return open.has(path) ? { focus: pathAt(at + 1) } : { open: path };
    case "ArrowLeft": {
      if (open.has(path) && row.node.children.length > 0) return { close: path };
      for (let i = at - 1; i >= 0; i--) {
        if ((rows[i]?.depth ?? 0) < row.depth) return { focus: pathAt(i) };
      }
      return {};
    }
    case " ":
    case "Enter":
      return { tick: path };
    default:
      return {};
  }
}

/** What the picker does for a way of leaving it or for "Untick all" (FR-433, FR-434). */
export type PickerExit = "Apply" | "Cancel" | "Close" | "Escape" | "Untick all";

/**
 * The state after `how`: `done` is whether the picker closes and `targets`
 * the new targets of the control, none unless Apply was chosen; "Untick all"
 * only unticks the entries (FR-434).
 */
// @req FR-434
export function exitPicker(
  picked: Link[],
  how: PickerExit,
  show: State,
): { picked: Link[]; done: boolean; targets: Link[] | null } {
  switch (how) {
    case "Apply":
      return { picked, done: true, targets: applyTargets(picked, show) };
    case "Untick all":
      return { picked: [], done: false, targets: null };
    default:
      return { picked, done: true, targets: null };
  }
}
