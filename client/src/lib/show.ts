// Show logic of the page; kept free of the DOM so that it can be tested.
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";
import { attributeLevel, fixtureAttributes, hasAttribute } from "./fixtureattributes";

/** The selection with `id` added, or removed if it was selected. */
export function toggle(selection: number[], id: number): number[] {
  return selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id];
}

/** Every attribute that at least one selected fixture has, in first-seen order. */
// @req FR-004
export function attributesOf(state: State, selection: number[]): Attribute[] {
  const result: Attribute[] = [];
  for (const fixture of state.fixtures) {
    if (!selection.includes(fixture.id)) continue;
    for (const attribute of fixtureAttributes(fixture)) {
      if (!result.includes(attribute)) result.push(attribute);
    }
  }
  return result;
}

/** The level of the first selected fixture (in selection order) that has the attribute. */
export function levelOf(state: State, selection: number[], attribute: Attribute): number {
  for (const id of selection) {
    const fixture = state.fixtures.find((f) => f.id === id);
    if (fixture && hasAttribute(fixture, attribute)) return attributeLevel(fixture, attribute);
  }
  return 0;
}

// @req FR-001
export function addFixtureMessage(
  name: string,
  typeName: string,
  mode: string,
  universe: number,
  address: number,
): ClientMessage {
  return { type: "AddFixture", name, type_name: typeName, mode, universe, address };
}

// @req FR-004
export function setMessage(
  selection: number[],
  attribute: Attribute,
  level: number,
): ClientMessage {
  return { type: "Set", fixtures: selection, attribute, level };
}

/** The messages that aim the selection at `pan` and `tilt` (percent) from the position pad. */
// @req FR-036
export function positionMessages(selection: number[], pan: number, tilt: number): ClientMessage[] {
  return [setMessage(selection, "Pan", pan), setMessage(selection, "Tilt", tilt)];
}

/** The names of the positions of `attribute` (gobo, colour wheel, prism) that
 * at least one selected fixture describes, in first-seen order. */
// @req FR-038
export function slotNames(state: State, selection: number[], attribute: Attribute): string[] {
  const names: string[] = [];
  for (const fixture of state.fixtures) {
    if (!selection.includes(fixture.id)) continue;
    const mode = state.fixture_types
      .find((t) => t.name === fixture.type_name)
      ?.modes.find((m) => m.name === fixture.mode);
    mode?.details.forEach((detail, i) => {
      if (mode.channels[i] !== attribute || detail.fine_of !== null) return;
      for (const range of detail.ranges) {
        if (!names.includes(range.name)) names.push(range.name);
      }
    });
  }
  return names;
}

/** The patch of a located fixture, as every device shows it. */
export type LocatedFixture = {
  name: string;
  type_name: string;
  mode: string;
  universe: number;
  address: number;
};

/** The patch of each located fixture, in the order they were located. */
// @req FR-217
export function locatedFixtures(state: State): LocatedFixture[] {
  return state.located.flatMap((id) => {
    const f = state.fixtures.find((fixture) => fixture.id === id);
    return f
      ? [
          {
            name: f.name,
            type_name: f.type_name,
            mode: f.mode,
            universe: f.universe,
            address: f.address,
          },
        ]
      : [];
  });
}
