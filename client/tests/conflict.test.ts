import { describe, expect, it } from "vitest";
import type { RouteSetting } from "../src/protocol/RouteSetting";
import type { UniverseState } from "../src/protocol/UniverseState";
import { applyUniverse, keepMine, onState, openUniverse, useTheirs } from "../src/lib/conflict";

const node: RouteSetting = { protocol: "ArtNet", target: "192.168.1.50", port_address: 0 };
const theirs: RouteSetting = { protocol: "ArtNet", target: "192.168.1.60", port_address: 0 };

function universes(routes: Record<number, RouteSetting | null>): UniverseState[] {
  return Object.entries(routes).map(([universe, route]) => ({
    universe: Number(universe),
    route,
    values: [],
    set_channels: [],
  }));
}

/** Universe 1 open on my phone with a new target typed. */
function typing() {
  const edit = openUniverse(1, node);
  return { ...edit, form: { ...edit.form, target: "10.0.0.7" } };
}

describe("another device changes the setting I am editing", () => {
  // @req US-050, FR-068
  it("keeps my input and shows the values set by the other device", () => {
    const edit = onState(typing(), universes({ 1: theirs, 2: null }));

    expect(edit.form.target).toBe("10.0.0.7");
    expect(edit.theirs).toEqual(theirs);
  });

  // @req US-050, FR-068
  it("shows their values and drops my input when I use their values", () => {
    const edit = useTheirs(onState(typing(), universes({ 1: theirs })));

    expect(edit.form.target).toBe("192.168.1.60");
    expect(edit.theirs).toBeNull();
  });

  // @req US-050, FR-068
  it("sets my input for every device when I apply it", () => {
    const edit = keepMine(onState(typing(), universes({ 1: theirs })));

    expect(edit.theirs).toBeNull();
    expect(applyUniverse(edit)).toEqual({
      type: "Assign",
      universe: 1,
      route: { protocol: "ArtNet", target: "10.0.0.7", port_address: 0 },
    });
  });

  // @req US-050, FR-068
  it("shows no notice when another device changes a different universe", () => {
    const edit = onState(typing(), universes({ 1: node, 2: theirs }));

    expect(edit.theirs).toBeNull();
    expect(edit.form.target).toBe("10.0.0.7");
  });
});
