// Changing the patch settings of several selected fixtures in one step.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FixtureEdit } from "../protocol/FixtureEdit";
import type { State } from "../protocol/State";
import { CHANNELS } from "./addresses";

/** One setting of a selection: its value where every selected fixture has the same one. */
export type Shared<T> = { same: true; value: T } | { same: false };

/** The patch settings of a selection, as the settings sheet shows them. */
export interface SharedSettings {
  name: Shared<string>;
  typeName: Shared<string>;
  mode: Shared<string>;
  universe: Shared<number>;
  address: Shared<number>;
  /** Why the mode cannot be changed, or null when it can. */
  modeLocked: string | null;
}

/** The patch of one selected fixture after a change. */
export interface PlannedFixture {
  id: number;
  name: string;
  mode: string;
  universe: number;
  address: number;
  /** Number of channels in the (new) mode. */
  channels: number;
}

/** What a change would do, before it is sent. */
export interface EditPlan {
  /** The selected fixtures after the change, in the order of selection. */
  fixtures: PlannedFixture[];
  /** Fixtures that would end beyond channel 512; then nothing may change. */
  beyondLastChannel: number[];
  /** Fixtures whose ranges would overlap; the change needs confirmation. */
  overlaps: number[];
}

/** The value all `values` share, or a mark that they differ. */
function shared<T>(values: T[]): Shared<T> {
  if (values.length === 0) return { same: false };
  const first = values[0] as T;
  return values.every((v) => v === first) ? { same: true, value: first } : { same: false };
}

/** The settings of the fixtures in `selection`, with differing ones marked. */
// @req FR-219, FR-221
export function sharedSettings(state: State, selection: number[]): SharedSettings {
  const fixtures = selection.flatMap((id) => state.fixtures.filter((f) => f.id === id));
  const typeName = shared(fixtures.map((f) => f.type_name));
  return {
    name: shared(fixtures.map((f) => f.name)),
    typeName,
    mode: shared(fixtures.map((f) => f.mode)),
    universe: shared(fixtures.map((f) => f.universe)),
    address: shared(fixtures.map((f) => f.address)),
    modeLocked: typeName.same ? null : "different fixture types",
  };
}

/** How pan and tilt of a selection are mounted, as the settings sheet shows it. */
export interface SharedOrientation {
  invertPan: Shared<boolean>;
  invertTilt: Shared<boolean>;
  swap: Shared<boolean>;
}

/**
 * Pan and tilt inverted or swapped for the fixtures in `selection` that have
 * pan or tilt, with differing ones marked; null when none of them has pan or tilt.
 */
// @req FR-219, FR-037
export function sharedOrientation(state: State, selection: number[]): SharedOrientation | null {
  const heads = selection.flatMap((id) =>
    state.fixtures.filter(
      (f) => f.id === id && (f.channels.includes("Pan") || f.channels.includes("Tilt")),
    ),
  );
  if (heads.length === 0) return null;
  return {
    invertPan: shared(heads.map((f) => f.invert_pan)),
    invertTilt: shared(heads.map((f) => f.invert_tilt)),
    swap: shared(heads.map((f) => f.swap)),
  };
}

/**
 * `name` for the fixture at `index` in the address order of `count` fixtures:
 * a name ending with a number counts up from it; on several fixtures any
 * other name gets a number from 1.
 */
// @req FR-530
export function numbered(name: string, index: number, count = 1): string {
  const match = /^(.*?)(\d+)$/.exec(name);
  if (match === null) return count > 1 ? `${name.trimEnd()} ${index + 1}` : name;
  if (index === 0) return name;
  const [, prefix = "", digits = ""] = match;
  const number = String(Number(digits) + index).padStart(digits.length, "0");
  return `${prefix}${number}`;
}

/** The fixtures in `selection` (in the order of their addresses) after `edit`, and what prevents it. */
// @req FR-002, FR-220, FR-222, FR-529, FR-530
export function planEdit(state: State, selection: number[], edit: FixtureEdit): EditPlan {
  const fixtures: PlannedFixture[] = selection.flatMap((id) =>
    state.fixtures
      .filter((f) => f.id === id)
      .map((f) => {
        const mode = edit.mode ?? f.mode;
        const channels =
          edit.mode === null
            ? f.channels.length
            : (state.fixture_types
                .find((t) => t.name === f.type_name)
                ?.modes.find((m) => m.name === mode)?.channels.length ?? f.channels.length);
        return {
          id: f.id,
          name: f.name,
          mode,
          universe: edit.universe ?? f.universe,
          address: f.address,
          channels,
        };
      }),
  );
  // @req FR-529, FR-530
  const before = new Map(state.fixtures.map((f) => [f.id, f.universe * 1000 + f.address]));
  fixtures.sort((a, b) => (before.get(a.id) ?? 0) - (before.get(b.id) ?? 0));
  if (edit.addresses !== null) {
    let next = edit.addresses.start;
    for (const f of fixtures) {
      f.address = next;
      next += Math.max(f.channels, 1) + edit.addresses.gap;
    }
  }
  if (edit.name !== null) {
    const name = edit.name;
    fixtures.forEach((f, i) => (f.name = numbered(name, i, fixtures.length)));
  }
  const beyondLastChannel = fixtures
    .filter((f) => f.address + Math.max(f.channels, 1) - 1 > CHANNELS)
    .map((f) => f.id);

  const selected = new Set(fixtures.map((f) => f.id));
  const after = [
    ...state.fixtures
      .filter((f) => !selected.has(f.id))
      .map((f) => ({
        id: f.id,
        universe: f.universe,
        address: f.address,
        channels: f.channels.length,
      })),
    ...fixtures,
  ];
  const last = (f: { address: number; channels: number }) =>
    f.address + Math.max(f.channels, 1) - 1;
  const overlaps = new Set<number>();
  for (const p of fixtures) {
    for (const f of after) {
      if (
        f.id !== p.id &&
        f.universe === p.universe &&
        f.address <= last(p) &&
        p.address <= last(f)
      ) {
        overlaps.add(p.id);
        overlaps.add(f.id);
      }
    }
  }
  return { fixtures, beyondLastChannel, overlaps: [...overlaps] };
}

/** The message that applies `edit` to the fixtures in `selection`. */
export function editMessage(
  selection: number[],
  edit: FixtureEdit,
  confirmed: boolean,
): ClientMessage {
  return { type: "EditFixtures", fixtures: selection, edit, confirmed };
}
