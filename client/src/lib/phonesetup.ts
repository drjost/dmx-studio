// The Setup tab of the phone layout: fixtures by group and quick fixes
// (US-107, ADR-0063).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FixtureState } from "../protocol/FixtureState";
import type { State } from "../protocol/State";

/** One header of the list: a group, or `null` for the fixtures in no group. */
export interface GroupedFixtures {
  group: string | null;
  fixtures: FixtureState[];
}

/**
 * The fixtures under their groups, in the order of the groups, with the
 * fixtures in no group last. With a search text only fixtures whose name or
 * fixture type contains it (any case) are listed, and headers without such
 * fixtures are left out; without one every group is listed, empty ones too.
 */
// @req FR-510
export function fixturesByGroup(show: State, text: string): GroupedFixtures[] {
  const needle = text.trim().toLowerCase();
  const matches = (f: FixtureState) =>
    needle === "" ||
    f.name.toLowerCase().includes(needle) ||
    f.type_name.toLowerCase().includes(needle);
  const byId = new Map(show.fixtures.map((f) => [f.id, f]));
  const list: GroupedFixtures[] = show.groups.map((g) => ({
    group: g.name,
    fixtures: g.fixtures.flatMap((id) => {
      const f = byId.get(id);
      return f && matches(f) ? [f] : [];
    }),
  }));
  const grouped = new Set(show.groups.flatMap((g) => g.fixtures));
  list.push({
    group: null,
    fixtures: show.fixtures.filter((f) => !grouped.has(f.id) && matches(f)),
  });
  return list.filter((g) => g.fixtures.length > 0 || (needle === "" && g.group !== null));
}

/** The settings a quick fix can change. */
export interface QuickFix {
  name: string;
  universe: number;
  address: number;
  /** The only group of the fixture, or `null` for none (Q-276). */
  group: string | null;
}

/** The messages that apply a quick fix to fixture `id`; none for settings left as they are. */
// @req FR-508
export function quickFixMessages(
  show: State,
  id: number,
  fix: QuickFix,
  confirmed = false,
): ClientMessage[] {
  const f = show.fixtures.find((x) => x.id === id);
  if (!f) return [];
  const messages: ClientMessage[] = [];
  const name = fix.name.trim();
  const changedName = name !== "" && name !== f.name;
  const changedUniverse = fix.universe !== f.universe;
  const changedAddress = fix.address !== f.address;
  if (changedName || changedUniverse || changedAddress) {
    messages.push({
      type: "EditFixtures",
      fixtures: [id],
      edit: {
        name: changedName ? name : null,
        mode: null,
        universe: changedUniverse ? fix.universe : null,
        addresses: changedAddress ? { start: fix.address, gap: 0 } : null,
      },
      confirmed,
    });
  }
  for (const g of show.groups) {
    const member = g.fixtures.includes(id);
    if (g.name === fix.group && !member) {
      messages.push({ type: "SetGroupFixtures", name: g.name, fixtures: [...g.fixtures, id] });
    } else if (g.name !== fix.group && member) {
      messages.push({
        type: "SetGroupFixtures",
        name: g.name,
        fixtures: g.fixtures.filter((x) => x !== id),
      });
    }
  }
  // Removals first, so that the fixture is never in two groups at once.
  return messages.sort((a, b) => order(a, fix.group) - order(b, fix.group));
}

function order(message: ClientMessage, group: string | null): number {
  if (message.type === "EditFixtures") return 0;
  return message.type === "SetGroupFixtures" && message.name === group ? 2 : 1;
}

/** The message that locates fixture `id`. */
// @req FR-508
export function locateMessage(id: number): ClientMessage {
  return { type: "Locate", fixtures: [id] };
}
