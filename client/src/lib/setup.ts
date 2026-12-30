// The Setup screen of UI concept 2 (US-130 to US-141, ADR-0071): the library
// tree and the queue of fixtures to add, automatic addresses, the patch tree
// by group, the address overview and the property panel of a selection.
import { addressText, rangeText as rangeOf } from "./format";
import type { NodeList } from "../protocol/NodeList";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FixtureEdit } from "../protocol/FixtureEdit";
import type { FixtureKey } from "../protocol/FixtureKey";
import type { FixtureState } from "../protocol/FixtureState";
import type { FixtureType } from "../protocol/FixtureType";
import type { Found } from "../protocol/Found";
import type { ModeSummary } from "../protocol/ModeSummary";
import type { State } from "../protocol/State";
import { CHANNELS } from "./addresses";
import { groupUsers } from "./groups";
import { shownName } from "./controlname";
import { GROUP_COLOURS, groupColour } from "./groupcolours";

export { GROUP_COLOURS, groupColour };
import { sharedOrientation, sharedSettings, type Shared, type SharedOrientation } from "./patch";

/** The highest universe automatic addresses use (Q-290). */
export const UNIVERSE_LIMIT = 64;

// ---------------------------------------------------------------- library

/** A fixture type in the library tree; `key` is null for a type of the project. */
export interface LibraryEntry {
  key: FixtureKey | null;
  manufacturer: string;
  name: string;
  modes: ModeSummary[];
}

/** The first level of the library tree. */
export interface TreeManufacturer {
  name: string;
  types: LibraryEntry[];
}

/** The fixture types of a library answer and of the project, project types first. */
export function libraryEntries(found: Found | undefined, own: FixtureType[]): LibraryEntry[] {
  const entries: LibraryEntry[] = own.map((t) => ({
    key: null,
    manufacturer: t.manufacturer,
    name: t.name,
    modes: t.modes.map((m) => ({ name: m.name, channels: m.channels.length })),
  }));
  for (const t of found?.types ?? []) {
    if (entries.some((e) => e.manufacturer === t.key.manufacturer && e.name === t.key.name)) {
      continue;
    }
    entries.push({
      key: t.key,
      manufacturer: t.key.manufacturer,
      name: t.key.name,
      modes: t.modes,
    });
  }
  return entries;
}

/** Whether manufacturer and name together contain `text`, ignoring case. */
// @req FR-301
export function matchesLibrary(
  entry: { manufacturer: string; name: string },
  text: string,
): boolean {
  const needle = text.trim().toLowerCase();
  return needle === "" || `${entry.manufacturer} ${entry.name}`.toLowerCase().includes(needle);
}

/**
 * The library as a tree of manufacturers and their fixture types, both in
 * alphabetical order; with a search text only the matching types.
 */
// @req FR-300, FR-301
export function libraryTree(entries: LibraryEntry[], text: string): TreeManufacturer[] {
  const byName = new Map<string, LibraryEntry[]>();
  for (const e of entries.filter((e) => matchesLibrary(e, text))) {
    const name = e.manufacturer || "Other";
    byName.set(name, [...(byName.get(name) ?? []), e]);
  }
  return [...byName.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([name, types]) => ({
      name,
      types: [...types].sort((a, b) => a.name.localeCompare(b.name)),
    }));
}

// ---------------------------------------------------------------- queue

/** A fixture waiting to be added. */
export interface Queued {
  key: FixtureKey | null;
  typeName: string;
  mode: string;
  channels: number;
}

/** The queue with one more fixture at its end. */
// @req FR-302
export function enqueue(queue: Queued[], entry: Queued): Queued[] {
  return [...queue, entry];
}

/** The queue without the entry at `index`. */
// @req FR-303
export function dequeue(queue: Queued[], index: number): Queued[] {
  return queue.filter((_, i) => i !== index);
}

const sameKey = (a: FixtureKey | null, b: FixtureKey | null) =>
  a === b ||
  (a !== null &&
    b !== null &&
    a.manufacturer === b.manufacturer &&
    a.name === b.name &&
    a.version === b.version &&
    a.changed === b.changed);

/** How many fixtures of this type and mode are queued. */
// @req FR-302
export function queuedOf(
  queue: Queued[],
  key: FixtureKey | null,
  typeName: string,
  mode: string,
): number {
  return queue.filter((q) => sameKey(q.key, key) && q.typeName === typeName && q.mode === mode)
    .length;
}

/** The number of queued fixtures and their channels. */
// @req FR-303
export function queueTotals(queue: Queued[]): { fixtures: number; channels: number } {
  return { fixtures: queue.length, channels: queue.reduce((n, q) => n + q.channels, 0) };
}

// ---------------------------------------------------------------- groups

/** The group of fixture `id`, or null. */
export function groupOf(show: State, id: number): string | null {
  return show.groups.find((g) => g.fixtures.includes(id))?.name ?? null;
}

/** The group all selected fixtures share, or null. */
// @req FR-310
export function selectionGroup(show: State, selection: number[]): string | null {
  if (selection.length === 0) return null;
  const groups = new Set(selection.map((id) => groupOf(show, id)));
  return groups.size === 1 ? ([...groups][0] ?? null) : null;
}

/** "Group" with the lowest number no other group uses. */
// @req FR-319
export function newGroupName(show: State): string {
  const names = new Set(show.groups.map((g) => g.name));
  let n = 1;
  while (names.has(`Group ${n}`)) n += 1;
  return `Group ${n}`;
}

/** Where moved fixtures go: a group, no group, or a new group. */
export type MoveTarget = string | null | { new: true };

/** The messages that move `ids` into a group, out of their groups, or into a new group. */
// @req FR-313, FR-317, FR-318, FR-319
export function moveMessages(show: State, ids: number[], to: MoveTarget): ClientMessage[] {
  if (ids.length === 0) return [];
  if (to !== null && typeof to === "object") {
    return [{ type: "SaveGroup", name: newGroupName(show), fixtures: ids }];
  }
  if (to === null) {
    return show.groups
      .filter((g) => g.fixtures.some((id) => ids.includes(id)))
      .map((g) => ({
        type: "SetGroupFixtures",
        name: g.name,
        fixtures: g.fixtures.filter((id) => !ids.includes(id)),
      }));
  }
  const target = show.groups.find((g) => g.name === to);
  if (!target) return [];
  const added = ids.filter((id) => !target.fixtures.includes(id));
  if (added.length === 0) return [];
  // The server takes the fixtures out of their other groups (FR-313).
  return [{ type: "SetGroupFixtures", name: to, fixtures: [...target.fixtures, ...added] }];
}

/** The message that renames a group, or null when the name is empty or unchanged. */
// @req FR-531
export function renameGroupMessage(from: string, to: string): ClientMessage | null {
  const name = to.trim();
  if (name === "" || name === from) return null;
  return { type: "RenameGroup", from, to: name };
}

/**
 * Deleting a group: the question to confirm when something uses it (FR-056),
 * otherwise the message. Its fixtures then show under "No group".
 */
// @req FR-532
export function deleteGroupMessages(
  show: State,
  group: string,
  confirmed: boolean,
): { question: string | null; messages: ClientMessage[] } {
  const users = groupUsers(group, show.layouts, show.effects?.instances ?? []);
  const question =
    users.length === 0
      ? null
      : `Group “${group}” is used by ${users.join(", ")}. Delete it anyway?`;
  if (question !== null && !confirmed) return { question, messages: [] };
  return { question, messages: [{ type: "DeleteGroup", name: group, confirmed: true }] };
}

// ---------------------------------------------------------------- addresses

const lastOf = (f: { address: number; channels: number }) =>
  f.address + Math.max(f.channels, 1) - 1;

interface Range {
  universe: number;
  address: number;
  channels: number;
}

const rangesOf = (show: State): Range[] =>
  show.fixtures.map((f) => ({
    universe: f.universe,
    address: f.address,
    channels: f.channels.length,
  }));

/** The first free start of `count` channels in `universe` at or after `from`. */
function firstFree(used: Range[], universe: number, from: number, count: number): number | null {
  const taken = used.filter((r) => r.universe === universe).sort((a, b) => a.address - b.address);
  let start = Math.max(from, 1);
  for (const r of taken) {
    if (lastOf(r) < start) continue;
    if (r.address > start + count - 1) break;
    start = lastOf(r) + 1;
  }
  return start + count - 1 <= CHANNELS ? start : null;
}

/** The highest end address in `universe`, 0 if it is empty. */
const endOf = (used: Range[], universe: number) =>
  Math.max(0, ...used.filter((r) => r.universe === universe).map(lastOf));

/** A fixture placed with an automatic address and name. */
export interface Placed {
  name: string;
  typeName: string;
  key: FixtureKey | null;
  mode: string;
  universe: number;
  address: number;
  channels: number;
}

/** Where queued fixtures go, or why they cannot be added. */
export interface Placement {
  fixtures: Placed[];
  group: string | null;
  error: string | null;
}

/** The place after the selection (FR-306): the first free range after `after`, then next universes. */
function afterSelection(
  used: Range[],
  after: { universe: number; end: number },
  count: number,
  limit: number,
): { universe: number; address: number } | null {
  for (let u = after.universe; u <= limit; u += 1) {
    const address = firstFree(used, u, u === after.universe ? after.end + 1 : 1, count);
    if (address !== null) return { universe: u, address };
  }
  return null;
}

/** The place after the highest used address (FR-307), then the next universe, then gaps. */
function afterHighest(
  used: Range[],
  count: number,
  limit: number,
): { universe: number; address: number } | null {
  if (used.length === 0) return count <= CHANNELS ? { universe: 1, address: 1 } : null;
  const top = Math.max(...used.map((r) => r.universe));
  const end = endOf(used, top);
  if (end + count <= CHANNELS) return { universe: top, address: end + 1 };
  if (top + 1 <= limit && count <= CHANNELS) return { universe: top + 1, address: 1 };
  for (let u = 1; u <= limit; u += 1) {
    const atEnd = endOf(used, u);
    if (atEnd + count <= CHANNELS) return { universe: u, address: atEnd + 1 };
  }
  for (let u = 1; u <= limit; u += 1) {
    const address = firstFree(used, u, 1, count);
    if (address !== null) return { universe: u, address };
  }
  return null;
}

/**
 * Automatic addresses, names and the group for the queued fixtures: after
 * the selection, or after the highest used address without one; into the
 * group `into` if given (also null for no group), otherwise the group of the
 * selection.
 */
// @req FR-304, FR-306, FR-307, FR-308, FR-309, FR-310, FR-311, FR-312
export function placeQueue(
  show: State,
  queue: Queued[],
  selection: number[],
  into?: string | null,
  limit: number = UNIVERSE_LIMIT,
): Placement {
  const group = into !== undefined ? into : selectionGroup(show, selection);
  const used = rangesOf(show);
  const selected = show.fixtures.filter((f) => selection.includes(f.id));
  let after: { universe: number; end: number } | null = null;
  for (const f of selected) {
    const end = lastOf({ address: f.address, channels: f.channels.length });
    if (
      !after ||
      f.universe > after.universe ||
      (f.universe === after.universe && end > after.end)
    ) {
      after = { universe: f.universe, end };
    }
  }
  const placed: Placed[] = [];
  for (const q of queue) {
    const previous = placed[placed.length - 1];
    const spot = previous
      ? afterSelection(
          used,
          { universe: previous.universe, end: lastOf(previous) },
          q.channels,
          limit,
        )
      : after
        ? afterSelection(used, after, q.channels, limit)
        : afterHighest(used, q.channels, limit);
    if (!spot) {
      return {
        fixtures: [],
        group,
        error: `No free addresses for ${q.typeName} (${q.mode}, ${q.channels} channels) up to universe ${limit}; nothing was added.`,
      };
    }
    const fixture = { ...spot, channels: q.channels };
    used.push(fixture);
    placed.push({ name: "", typeName: q.typeName, key: q.key, mode: q.mode, ...fixture });
  }
  nameAdded(show, placed);
  return { fixtures: placed, group, error: null };
}

/** Names placed fixtures "<type> <n>", running on per type in address order (FR-311). */
// @req FR-311
function nameAdded(show: State, placed: Placed[]) {
  const counts = new Map<string, number>();
  for (const f of show.fixtures) counts.set(f.type_name, (counts.get(f.type_name) ?? 0) + 1);
  for (const p of [...placed].sort((a, b) => a.universe - b.universe || a.address - b.address)) {
    const n = (counts.get(p.typeName) ?? 0) + 1;
    counts.set(p.typeName, n);
    p.name = `${p.typeName} ${n}`;
  }
}

/** A copy of the patched fixture `of`, placed as an added fixture. */
export interface Copied extends Placed {
  of: number;
}

/** Where the copies of fixtures go, or why they cannot be added. */
export interface Duplication extends Placement {
  fixtures: Copied[];
}

/**
 * Copies of the fixtures `ids`, in patch order: each in the first free range
 * after its original (FR-306, FR-308), named as an added fixture (FR-311);
 * none when one does not fit (FR-309).
 */
// @req FR-712, FR-306, FR-308, FR-309, FR-311
export function placeDuplicates(
  show: State,
  ids: number[],
  limit: number = UNIVERSE_LIMIT,
): Duplication {
  const used = rangesOf(show);
  const originals = show.fixtures
    .filter((f) => ids.includes(f.id))
    .sort((a, b) => a.universe - b.universe || a.address - b.address);
  const placed: Copied[] = [];
  for (const f of originals) {
    const channels = f.channels.length;
    const end = lastOf({ address: f.address, channels });
    const spot = afterSelection(used, { universe: f.universe, end }, channels, limit);
    if (!spot) {
      return {
        fixtures: [],
        group: null,
        error: `No free addresses for a copy of ${f.name} (${f.mode}, ${channels} channels) up to universe ${limit}; nothing was duplicated.`,
      };
    }
    const range = { ...spot, channels };
    used.push(range);
    placed.push({ name: "", typeName: f.type_name, key: null, mode: f.mode, of: f.id, ...range });
  }
  nameAdded(show, placed);
  return { fixtures: placed, group: null, error: null };
}

/** The message that adds the copies in one step. */
// @req FR-712
export function duplicateMessage(duplication: Duplication): ClientMessage {
  return {
    type: "DuplicateFixtures",
    fixtures: duplication.fixtures.map((f) => ({
      of: f.of,
      name: f.name,
      universe: f.universe,
      address: f.address,
    })),
  };
}

/** Input types that take no typed text: Ctrl+D duplicates while they have the focus. */
const NOT_TEXT = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "color"]);

/** Whether `target` takes typed text: a text input, a text area, a select or an editable element. */
function isTextField(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  if (target instanceof HTMLInputElement) return !NOT_TEXT.has(target.type);
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  return target.closest('[contenteditable]:not([contenteditable="false"])') !== null;
}

/** Whether a key press is the duplicate shortcut: Ctrl+D, Cmd+D on macOS, with fixtures selected. */
// @req FR-713
export function duplicateShortcut(
  event: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey"> & {
    target: EventTarget | null;
  },
  selected: number,
  mac: boolean,
): boolean {
  if (selected === 0 || event.key.toLowerCase() !== "d") return false;
  if (event.shiftKey || event.altKey) return false;
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  return modifier && !isTextField(event.target);
}

/** The message that adds the placed fixtures in one step. */
// @req FR-305
export function addMessage(placement: Placement): ClientMessage {
  return {
    type: "AddFixtures",
    group: placement.group,
    fixtures: placement.fixtures.map((f) => ({
      name: f.name,
      type_name: f.typeName,
      mode: f.mode,
      universe: f.universe,
      address: f.address,
      ...(f.key ? { key: f.key } : {}),
    })),
  };
}

/**
 * The IDs of the placed fixtures once the server shows them: new fixtures
 * (not in `known`) at their places with their names; null until all arrived.
 */
// @req FR-305, FR-712
export function arrived(show: State, placement: Placement, known: Set<number>): number[] | null {
  const added = placement.fixtures.flatMap((p) =>
    show.fixtures
      .filter(
        (f) =>
          !known.has(f.id) &&
          f.universe === p.universe &&
          f.address === p.address &&
          f.name === p.name,
      )
      .map((f) => f.id),
  );
  return added.length === placement.fixtures.length ? added : null;
}

/** "Universe 1, 17 to 32, into group Front": where the queue goes. */
// @req FR-304
export function placementSummary(placement: Placement): string {
  const first = placement.fixtures[0];
  const last = placement.fixtures[placement.fixtures.length - 1];
  const into = placement.group === null ? "into no group" : `into group ${placement.group}`;
  if (!first || !last) return into;
  const range =
    first.universe === last.universe
      ? `Universe ${first.universe}, ${first.address} to ${lastOf(last)}`
      : `Universe ${first.universe}, ${first.address} to universe ${last.universe}, ${lastOf(last)}`;
  return `${range}, ${into}`;
}

/** "1.41 – 1.72": the addresses the queue takes, in the button "Add to patch (…)"; "auto" without a place. */
// @req FR-304, FR-305
export function queuePreview(placement: Placement | undefined): string {
  const first = placement?.fixtures[0];
  const last = placement?.fixtures[placement.fixtures.length - 1];
  if (!placement || placement.error !== null || !first || !last) return "auto";
  return rangeOf(first, { universe: last.universe, address: last.address + last.channels - 1 });
}

/**
 * The universes the placed fixtures use that have no node: without an
 * assigned output, or with the warning of FR-090 from the node list (Q-293).
 */
// @req FR-528, FR-090
export function universesWithoutOutput(
  show: State,
  placement: Placement,
  nodes?: NodeList,
): number[] {
  const routed = new Set(show.universes.filter((u) => u.route !== null).map((u) => u.universe));
  const warned = new Set((nodes?.warnings ?? []).map((w) => w.universe));
  return [...new Set(placement.fixtures.map((f) => f.universe))]
    .filter((u) => !routed.has(u) || warned.has(u))
    .sort((a, b) => a - b);
}

// ---------------------------------------------------------------- patch tree

/** What a fixture's addresses share with others (FR-320). */
export type Note =
  | { kind: "same"; others: string[]; shared: number }
  | { kind: "overlap"; others: string[]; shared: number };

/** "1.17 – 1.32": universe and first to last address. */
export function rangeText(f: { universe: number; address: number; channels: number }): string {
  return addressText(f.universe, f.address, lastOf(f));
}

const span = (f: FixtureState) => ({
  universe: f.universe,
  address: f.address,
  channels: f.channels.length,
});

/** The overlap note of fixture `f`, or null if it shares no channel. */
// @req FR-320
export function overlapNote(show: State, f: FixtureState): Note | null {
  const mine = span(f);
  const others = show.fixtures.filter(
    (o) =>
      o.id !== f.id &&
      o.universe === f.universe &&
      o.address <= lastOf(mine) &&
      f.address <= lastOf(span(o)),
  );
  if (others.length === 0) return null;
  let shared = 0;
  for (let a = f.address; a <= lastOf(mine); a += 1) {
    if (others.some((o) => o.address <= a && a <= lastOf(span(o)))) shared += 1;
  }
  const names = others.map((o) => o.name);
  const same = others.every(
    (o) => o.address === f.address && o.channels.length === f.channels.length,
  );
  return same
    ? { kind: "same", others: names, shared }
    : { kind: "overlap", others: names, shared };
}

/** A row of the patch tree. */
export interface TreeFixture {
  fixture: FixtureState;
  range: string;
  note: Note | null;
}

/** A section of the patch tree: a group, or null for "No group". */
export interface TreeSection {
  group: string | null;
  colour: string;
  fixtures: TreeFixture[];
  /** From the first to the last address of its fixtures, "" when empty. */
  range: string;
  /** How many of its fixtures are selected. */
  selected: number;
}

const byAddress = (a: FixtureState, b: FixtureState) =>
  a.universe - b.universe || a.address - b.address || a.id - b.id;

/** The fixtures of the section `group` (null: in no group), by universe and address. */
function sectionFixtures(show: State, group: string | null): FixtureState[] {
  if (group === null) {
    const grouped = new Set(show.groups.flatMap((g) => g.fixtures));
    return show.fixtures.filter((f) => !grouped.has(f.id)).sort(byAddress);
  }
  const ids = show.groups.find((g) => g.name === group)?.fixtures ?? [];
  return show.fixtures.filter((f) => ids.includes(f.id)).sort(byAddress);
}

/**
 * The fixtures whose name, fixture type or group contains `text`, ignoring
 * case; `null` without a search text, when every fixture is listed.
 */
// @req FR-1092
export function matchingFixtures(show: State, text: string): Set<number> | null {
  const needle = text.trim().toLowerCase();
  if (needle === "") return null;
  const has = (s: string) => s.toLowerCase().includes(needle);
  const grouped = show.groups.filter((g) => has(g.name)).flatMap((g) => g.fixtures);
  return new Set([
    ...grouped,
    ...show.fixtures.filter((f) => has(f.name) || has(f.type_name)).map((f) => f.id),
  ]);
}

/** The patch as one section per group and one for the fixtures in no group. */
// @req FR-314, FR-316, FR-320
export function patchTree(show: State, selection: number[]): TreeSection[] {
  const groups: (string | null)[] = [...show.groups.map((g) => g.name), null];
  return groups.map((group) => {
    const fixtures = sectionFixtures(show, group);
    const first = fixtures[0];
    const last = fixtures.reduce<FixtureState | undefined>(
      (best, f) =>
        !best ||
        f.universe > best.universe ||
        (f.universe === best.universe && lastOf(span(f)) > lastOf(span(best)))
          ? f
          : best,
      undefined,
    );
    return {
      group,
      colour: groupColour(show, group),
      fixtures: fixtures.map((f) => ({
        fixture: f,
        range: rangeText(span(f)),
        note: overlapNote(show, f),
      })),
      range:
        first && last
          ? rangeOf(first, { universe: last.universe, address: lastOf(span(last)) })
          : "",
      selected: fixtures.filter((f) => selection.includes(f.id)).length,
    };
  });
}

/** The selection with fixture `id` added, or taken out if it was selected. */
// @req FR-315
export function toggleFixture(selection: number[], id: number): number[] {
  return selection.includes(id) ? selection.filter((x) => x !== id) : [...selection, id];
}

/** The selection with every fixture of the section added, or all taken out if all were selected. */
// @req FR-316
export function toggleGroup(show: State, selection: number[], group: string | null): number[] {
  const ids =
    group === null
      ? sectionFixtures(show, null).map((f) => f.id)
      : [...(show.groups.find((g) => g.name === group)?.fixtures ?? [])];
  if (ids.length > 0 && ids.every((id) => selection.includes(id))) {
    return selection.filter((id) => !ids.includes(id));
  }
  return [...selection, ...ids.filter((id) => !selection.includes(id))];
}

// ---------------------------------------------------------------- removing

/** The scenes and controls that use the fixtures `ids`. */
// @req FR-396, FR-534
export function fixtureUsers(show: State, ids: number[]): string[] {
  const uses = (list: number[]) => list.some((id) => ids.includes(id));
  const users: string[] = [];
  for (const s of show.scenes) {
    if (
      s.values.some((v) => ids.includes(v.fixture)) ||
      (s.colours ?? []).some((c) => ids.includes(c.fixture))
    ) {
      users.push(`scene ${s.name}`);
    }
  }
  for (const c of show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls)) {
    const link = c.link;
    if (link?.type === "Flash" && "fixtures" in link.target && uses(link.target.fixtures)) {
      users.push(`control ${shownName(c)}`);
    }
  }
  return users;
}

/** The question to confirm before removing fixtures in use, or null. */
// @req FR-534
export function removeQuestion(show: State, ids: number[]): string | null {
  const users = fixtureUsers(show, ids);
  if (users.length === 0) return null;
  const names = show.fixtures.filter((f) => ids.includes(f.id)).map((f) => f.name);
  const verb = names.length === 1 ? "is" : "are";
  return `${names.join(", ")} ${verb} used by ${users.join(", ")}. Delete anyway?`;
}

/** The message that removes fixtures from the patch. */
// @req FR-321
export function removeMessage(ids: number[], confirmed: boolean): ClientMessage {
  return { type: "RemoveFixtures", fixtures: ids, confirmed };
}

// ---------------------------------------------------------------- address overview

/** One of the 512 addresses of a universe. */
export interface Cell {
  address: number;
  fixtures: number[];
  names: string[];
  /** The group colour of its first fixture, null when free. */
  colour: string | null;
  shared: boolean;
  selected: boolean;
}

/** The 512 addresses of `universe`. */
// @req FR-323
export function addressCells(show: State, universe: number, selection: number[]): Cell[] {
  const cells: Cell[] = Array.from({ length: CHANNELS }, (_, i) => ({
    address: i + 1,
    fixtures: [],
    names: [],
    colour: null,
    shared: false,
    selected: false,
  }));
  for (const f of [...show.fixtures].sort(byAddress)) {
    if (f.universe !== universe) continue;
    for (let a = f.address; a <= Math.min(lastOf(span(f)), CHANNELS); a += 1) {
      const cell = cells[a - 1];
      if (!cell) continue;
      cell.fixtures.push(f.id);
      cell.names.push(f.name);
      cell.colour ??= groupColour(show, groupOf(show, f.id));
      cell.shared = cell.fixtures.length > 1;
      cell.selected ||= selection.includes(f.id);
    }
  }
  return cells;
}

/** The fixtures a click on a used cell selects. */
// @req FR-325
export function cellSelection(cell: Cell): number[] {
  return [...cell.fixtures];
}

/** Universe 1 and every universe a fixture uses, with its number of used addresses. */
// @req FR-324
export function universeTabs(show: State): { universe: number; used: number }[] {
  const universes = [...new Set([1, ...show.fixtures.map((f) => f.universe)])].sort(
    (a, b) => a - b,
  );
  return universes.map((universe) => ({
    universe,
    used: addressCells(show, universe, []).filter((c) => c.fixtures.length > 0).length,
  }));
}

/** The fixtures of `universe` by start address, for the list below the cells. */
// @req FR-326
export function universeFixtures(show: State, universe: number): TreeFixture[] {
  return show.fixtures
    .filter((f) => f.universe === universe)
    .sort(byAddress)
    .map((f) => ({ fixture: f, range: rangeText(span(f)), note: overlapNote(show, f) }));
}

/** Each channel of a fixture with its address and function. */
// @req FR-326
export function channelList(f: FixtureState): { address: number; function: string }[] {
  return f.channels.map((attribute, i) => ({ address: f.address + i, function: attribute }));
}

// ---------------------------------------------------------------- property panel

/** What the property panel shows for a selection. */
export interface PanelSettings {
  name: Shared<string>;
  typeName: Shared<string>;
  mode: Shared<string>;
  universe: Shared<number>;
  address: Shared<number>;
  group: Shared<string | null>;
  /** Only when every selected fixture has pan and tilt. */
  movement: SharedOrientation | null;
  modeLocked: string | null;
}

function shared<T>(values: T[]): Shared<T> {
  const first = values[0];
  if (values.length === 0 || first === undefined) return { same: false };
  return values.every((v) => v === first) ? { same: true, value: first } : { same: false };
}

/** The settings of the selection, "Differs" where the fixtures do not share them. */
// @req FR-327
export function panelSettings(show: State, selection: number[]): PanelSettings {
  const fixtures = show.fixtures.filter((f) => selection.includes(f.id));
  const heads = fixtures.every((f) => f.channels.includes("Pan") && f.channels.includes("Tilt"));
  return {
    ...sharedSettings(show, selection),
    group: shared(fixtures.map((f) => groupOf(show, f.id))),
    movement: fixtures.length > 0 && heads ? sharedOrientation(show, selection) : null,
  };
}

/** The values the operator entered in the panel; only touched fields are present. */
export interface PanelInput {
  name?: string;
  mode?: string;
  universe?: number;
  address?: number;
  gap?: number | null;
  group?: string | null;
  invertPan?: boolean;
  invertTilt?: boolean;
  swap?: boolean;
}

/** The changes of the panel: the patch edit (null if none) and the group, if changed. */
export interface PanelChanges {
  edit: FixtureEdit | null;
  group?: string | null;
}

const differs = <T>(s: Shared<T>, value: T | undefined): value is T =>
  value !== undefined && (!s.same || s.value !== value);

/** Only the fields the operator changed since the panel showed the selection. */
// @req FR-328, FR-529, FR-530
export function panelChanges(initial: PanelSettings, input: PanelInput): PanelChanges {
  const edit: FixtureEdit = { name: null, mode: null, universe: null, addresses: null };
  let changed = false;
  const name = input.name?.trim();
  if (name && differs(initial.name, name)) {
    edit.name = name;
    changed = true;
  }
  if (input.mode && differs(initial.mode, input.mode)) {
    edit.mode = input.mode;
    changed = true;
  }
  if (differs(initial.universe, input.universe)) {
    edit.universe = input.universe;
    changed = true;
  }
  const gap = input.gap ?? 0;
  if (input.address !== undefined && (differs(initial.address, input.address) || gap !== 0)) {
    edit.addresses = { start: input.address, gap };
    changed = true;
  }
  const m = initial.movement;
  if (m) {
    if (differs(m.invertPan, input.invertPan)) {
      edit.invert_pan = input.invertPan;
      changed = true;
    }
    if (differs(m.invertTilt, input.invertTilt)) {
      edit.invert_tilt = input.invertTilt;
      changed = true;
    }
    if (differs(m.swap, input.swap)) {
      edit.swap = input.swap;
      changed = true;
    }
  }
  const result: PanelChanges = { edit: changed ? edit : null };
  if (differs(initial.group, input.group)) result.group = input.group;
  return result;
}

/** The messages that apply the panel's changes to the selection. */
// @req FR-328
export function panelMessages(
  show: State,
  selection: number[],
  changes: PanelChanges,
  confirmed = false,
): ClientMessage[] {
  const messages: ClientMessage[] = [];
  if (changes.edit) {
    messages.push({ type: "EditFixtures", fixtures: selection, edit: changes.edit, confirmed });
  }
  if (changes.group !== undefined) messages.push(...moveMessages(show, selection, changes.group));
  return messages;
}

/** What an entered universe and start address would do before they are applied. */
export interface AddressWarning {
  range: string;
  /** Fixtures outside the selection whose addresses the new ranges would use. */
  others: string[];
  /** Whether a range would run past channel 512. */
  beyond: boolean;
}

/** The ranges the selection would use from `address` with `gap`, in address order. */
// @req FR-329, FR-529
export function addressWarning(
  show: State,
  selection: number[],
  universe: number,
  address: number,
  gap: number | null,
): AddressWarning {
  const fixtures = show.fixtures.filter((f) => selection.includes(f.id)).sort(byAddress);
  const ranges: Range[] = [];
  let next = address;
  for (const f of fixtures) {
    ranges.push({ universe, address: next, channels: f.channels.length });
    next += Math.max(f.channels.length, 1) + (gap ?? 0);
  }
  const first = ranges[0];
  const last = ranges[ranges.length - 1];
  const others = show.fixtures
    .filter((o) => !selection.includes(o.id) && o.universe === universe)
    .filter((o) => ranges.some((r) => o.address <= lastOf(r) && r.address <= lastOf(span(o))))
    .map((o) => o.name);
  return {
    range: first && last ? addressText(universe, first.address, lastOf(last)) : "",
    others,
    beyond: ranges.some((r) => lastOf(r) > CHANNELS),
  };
}
