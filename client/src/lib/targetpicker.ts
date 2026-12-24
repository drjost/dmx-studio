// The target picker: a tree of groups, fixtures and their channels to link a
// control to (FR-410). Reused by the linking screens (FR-414 to FR-439).
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";

export interface PickerEntry {
  /** Unique key of the entry in the tree. */
  key: string;
  link: Link;
  label: string;
  /** Second line, e.g. the DMX address. */
  detail: string;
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
        label: `${g.name} · ${c.name}`,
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
      detail: `${f.type_name} · ${f.universe}.${f.address}`,
      depth: 0,
      section: "Fixtures",
    });
    f.channels.forEach((attribute, i) => {
      const channel = f.address + i;
      entries.push({
        key: `channel:${f.universe}.${channel}`,
        link: { type: "Channel", universe: f.universe, channel },
        label: `${f.name} · ${attribute}`,
        detail: `${f.universe}.${channel}`,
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
    e.label.toLowerCase().includes(q) || e.detail.toLowerCase().includes(q);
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
