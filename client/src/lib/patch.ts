// Changing the patch settings of several selected fixtures in one step.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FixtureEdit } from "../protocol/FixtureEdit";
import type { State } from "../protocol/State";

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

/** The settings of the fixtures in `selection`, with differing ones marked. */
export function sharedSettings(state: State, selection: number[]): SharedSettings {
  void [state, selection];
  const differs = { same: false } as const;
  return {
    name: differs,
    typeName: differs,
    mode: differs,
    universe: differs,
    address: differs,
    modeLocked: null,
  };
}

/** The fixtures in `selection` (in that order) after `edit`, and what prevents it. */
export function planEdit(state: State, selection: number[], edit: FixtureEdit): EditPlan {
  void [state, selection, edit];
  return { fixtures: [], beyondLastChannel: [], overlaps: [] };
}

/** The message that applies `edit` to the fixtures in `selection`. */
export function editMessage(
  selection: number[],
  edit: FixtureEdit,
  confirmed: boolean,
): ClientMessage {
  void [selection, edit, confirmed];
  return { type: "ListProjects" };
}
