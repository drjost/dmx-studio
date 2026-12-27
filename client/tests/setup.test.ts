import { describe, expect, it } from "vitest";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { Found } from "../src/protocol/Found";
import type { State } from "../src/protocol/State";
import {
  GROUP_COLOURS,
  addMessage,
  addressCells,
  addressWarning,
  channelList,
  dequeue,
  enqueue,
  fixtureUsers,
  groupColour,
  libraryEntries,
  libraryTree,
  moveMessages,
  newGroupName,
  panelChanges,
  panelMessages,
  panelSettings,
  patchTree,
  placeQueue,
  placementSummary,
  queuePreview,
  queueTotals,
  queuedOf,
  removeQuestion,
  renameGroupMessage,
  deleteGroupMessages,
  cellSelection,
  toggleFixture,
  selectionGroup,
  toggleGroup,
  universeFixtures,
  universeTabs,
  universesWithoutOutput,
  type Queued,
} from "../src/lib/setup";

function fixture(
  id: number,
  name: string,
  universe: number,
  address: number,
  count: number,
  extra: Partial<FixtureState> = {},
): FixtureState {
  return {
    id,
    name,
    type_name: "Par",
    mode: `${count}ch`,
    universe,
    address,
    channels: Array.from({ length: count }, () => "Intensity" as const),
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
    ...extra,
  };
}

function show(fixtures: FixtureState[] = [], groups: State["groups"] = []): State {
  return {
    fixture_types: [],
    fixtures,
    universes: [],
    scenes: [],
    groups,
    palettes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    located: [],
    layouts: [],
    grand_master: 100,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
  };
}

const key = (manufacturer: string, name: string) => ({
  manufacturer,
  name,
  version: null,
  changed: false,
});

const found: Found = {
  more: false,
  types: [
    {
      key: key("Astera", "AX1"),
      source: { kind: "Created" },
      modes: [
        { name: "4ch", channels: 4 },
        { name: "8ch", channels: 8 },
      ],
    },
    {
      key: key("Robe", "Spiider"),
      source: { kind: "Created" },
      modes: [{ name: "Mode 1", channels: 30 }],
    },
    {
      key: key("Astera", "Titan Tube"),
      source: { kind: "Created" },
      modes: [{ name: "16ch", channels: 16 }],
    },
  ],
};

const queued = (typeName: string, channels: number, mode = `${channels}ch`): Queued => ({
  key: key("Acme", typeName),
  typeName,
  mode,
  channels,
});

describe("library tree", () => {
  // @req US-130, FR-300
  it("groups the fixture types by manufacturer with their modes and channels", () => {
    const tree = libraryTree(libraryEntries(found, []), "");

    expect(tree.map((m) => [m.name, m.types.map((t) => t.name)])).toEqual([
      ["Astera", ["AX1", "Titan Tube"]],
      ["Robe", ["Spiider"]],
    ]);
    expect(tree[0]?.types[0]?.modes).toEqual([
      { name: "4ch", channels: 4 },
      { name: "8ch", channels: 8 },
    ]);
  });

  // @req US-130, FR-301
  it("keeps only types whose manufacturer and name together contain the search text", () => {
    const tree = libraryTree(libraryEntries(found, []), "ASTERA ax");

    expect(tree.map((m) => [m.name, m.types.map((t) => t.name)])).toEqual([["Astera", ["AX1"]]]);
  });

  // @req US-130, FR-300
  it("lists the fixture types of the project as well, without a library key", () => {
    const own = {
      manufacturer: "Own",
      name: "Strip",
      version: null,
      changed: false,
      source: { kind: "Created" as const },
      modes: [
        { name: "3ch", channels: ["Red" as const, "Green" as const, "Blue" as const], details: [] },
      ],
    };
    const tree = libraryTree(libraryEntries(undefined, [own]), "");

    expect(tree).toEqual([
      {
        name: "Own",
        types: [
          { key: null, manufacturer: "Own", name: "Strip", modes: [{ name: "3ch", channels: 3 }] },
        ],
      },
    ]);
  });
});

describe("queue of fixtures to add", () => {
  // @req US-131, FR-302
  it("adds one fixture per click, also of a mode already queued, and counts them per mode", () => {
    let queue: Queued[] = [];
    queue = enqueue(queue, queued("AX1", 8));
    queue = enqueue(queue, queued("Spiider", 30));
    queue = enqueue(queue, queued("AX1", 8));

    expect(queue.map((q) => q.typeName)).toEqual(["AX1", "Spiider", "AX1"]);
    expect(queuedOf(queue, key("Acme", "AX1"), "AX1", "8ch")).toBe(2);
    expect(queuedOf(queue, key("Acme", "AX1"), "AX1", "4ch")).toBe(0);
  });

  // @req US-131, FR-303
  it("counts fixtures and channels and removes a single entry", () => {
    const queue = [queued("AX1", 8), queued("Spiider", 30), queued("AX1", 8)];

    expect(queueTotals(queue)).toEqual({ fixtures: 3, channels: 46 });
    expect(dequeue(queue, 1).map((q) => q.typeName)).toEqual(["AX1", "AX1"]);
  });
});

describe("automatic addresses", () => {
  // @req US-132, FR-306, FR-308
  it("places after the selected fixture with the highest end address, in the first free range", () => {
    const patch = show([
      fixture(1, "A", 1, 1, 16),
      fixture(2, "B", 1, 17, 16),
      fixture(3, "C", 1, 40, 10),
    ]);

    const placed = placeQueue(patch, [queued("AX1", 8), queued("AX1", 8)], [1, 2]);

    // After B (ends at 32): 33 to 39 is too small for 8 channels, so 50.
    expect(placed.error).toBeNull();
    expect(placed.fixtures.map((f) => [f.universe, f.address])).toEqual([
      [1, 50],
      [1, 58],
    ]);
  });

  // @req US-132, FR-306
  it("goes on in the next universe when nothing is free after the selection", () => {
    const patch = show([fixture(1, "A", 1, 1, 500), fixture(2, "B", 2, 1, 4)]);

    const placed = placeQueue(patch, [queued("AX1", 16)], [1]);

    expect(placed.fixtures.map((f) => [f.universe, f.address])).toEqual([[2, 5]]);
  });

  // @req US-132, FR-307
  it("places after the highest used address without a selection, then in the next universe", () => {
    const patch = show([fixture(1, "A", 1, 1, 10), fixture(2, "B", 2, 1, 500)]);

    const placed = placeQueue(patch, [queued("AX1", 16), queued("AX1", 16)], []);

    expect(placed.fixtures.map((f) => [f.universe, f.address])).toEqual([
      [3, 1],
      [3, 17],
    ]);
  });

  // @req US-132, FR-307
  it("starts at universe 1 address 1 in an empty patch", () => {
    const placed = placeQueue(show(), [queued("AX1", 4)], []);

    expect(placed.fixtures.map((f) => [f.universe, f.address])).toEqual([[1, 1]]);
  });

  // @req US-132, FR-307, FR-308
  it("fills the first free gap only when no universe up to the limit has room at its end", () => {
    const patch = show([fixture(1, "A", 1, 1, 10), fixture(2, "B", 1, 30, 483)]);

    const placed = placeQueue(patch, [queued("AX1", 8)], [], undefined, 1);

    expect(placed.fixtures.map((f) => [f.universe, f.address])).toEqual([[1, 11]]);
  });

  // @req US-132, FR-309
  it("places none and names the queued fixture that finds no free range", () => {
    const patch = show([fixture(1, "A", 1, 1, 500)]);

    const placed = placeQueue(patch, [queued("AX1", 8), queued("Spiider", 30)], [], undefined, 1);

    expect(placed.fixtures).toEqual([]);
    expect(placed.error).toContain("Spiider");
  });

  // @req US-132, FR-311
  it("names added fixtures with a running number per fixture type in address order", () => {
    const patch = show([
      fixture(1, "AX1 1", 1, 1, 8, { type_name: "AX1" }),
      fixture(2, "AX1 2", 1, 9, 8, { type_name: "AX1" }),
    ]);

    const placed = placeQueue(
      patch,
      [queued("AX1", 8), queued("Spiider", 30), queued("AX1", 8)],
      [],
    );

    expect(placed.fixtures.map((f) => f.name)).toEqual(["AX1 3", "Spiider 1", "AX1 4"]);
  });

  // @req US-133, FR-312
  it("places a dragged mode after the highest used address, into the group it was dropped on", () => {
    const patch = show([fixture(1, "A", 1, 1, 16)], [{ name: "Front", fixtures: [1] }]);

    const placed = placeQueue(patch, [queued("AX1", 8)], [], null);

    expect(placed.group).toBeNull();
    expect(placed.fixtures.map((f) => [f.universe, f.address])).toEqual([[1, 17]]);
  });

  // @req US-132, FR-305
  it("sends all placed fixtures in one message with their group", () => {
    const placed = placeQueue(show(), [queued("AX1", 8)], [], "Front");

    expect(addMessage(placed)).toEqual({
      type: "AddFixtures",
      group: "Front",
      fixtures: [
        {
          name: "AX1 1",
          type_name: "AX1",
          mode: "8ch",
          universe: 1,
          address: 1,
          key: key("Acme", "AX1"),
        },
      ],
    });
  });

  // @req US-131, FR-304
  it("names the address range and the group before the fixtures are added", () => {
    const patch = show([fixture(1, "A", 1, 1, 16)], [{ name: "Front", fixtures: [1] }]);

    const placed = placeQueue(patch, [queued("AX1", 8), queued("AX1", 8)], [1]);

    expect(placementSummary(placed)).toBe("Universe 1, 17 to 32, into group Front");
    expect(placementSummary(placeQueue(show(), [queued("AX1", 8)], []))).toBe(
      "Universe 1, 1 to 8, into no group",
    );
  });

  // @req US-131, FR-304, FR-305
  it("shows the address range of the queue on the button, and auto without a queue", () => {
    const patch = show([fixture(1, "A", 1, 1, 16)], [{ name: "Front", fixtures: [1] }]);

    expect(queuePreview(placeQueue(patch, [queued("AX1", 8), queued("AX1", 8)], [1]))).toBe(
      "1.17 – 1.32",
    );
    expect(queuePreview(undefined)).toBe("auto");
  });

  // @req US-132, FR-528
  it("names the universes that the added fixtures use and that have no output", () => {
    const patch = show([fixture(1, "A", 1, 1, 500)]);
    patch.universes = [
      {
        universe: 1,
        route: { protocol: "ArtNetAuto", port_address: 0 },
        values: [],
        set_channels: [],
      },
    ];

    const placed = placeQueue(patch, [queued("AX1", 8), queued("AX1", 16)], [1]);

    expect(universesWithoutOutput(patch, placed)).toEqual([2]);
  });

  // @req US-132, FR-528, FR-090
  it("also names a universe whose output has no reachable node", () => {
    const patch = show([fixture(1, "A", 1, 1, 500)]);
    patch.universes = [
      {
        universe: 1,
        route: { protocol: "ArtNet", target: "192.168.1.70", port_address: 0 },
        values: [],
        set_channels: [],
      },
      {
        universe: 2,
        route: { protocol: "ArtNetAuto", port_address: 1 },
        values: [],
        set_channels: [],
      },
    ];
    const nodes = {
      nodes: [],
      warnings: [{ universe: 1, warning: "NoReachableNode" as const }],
      ping_available: false,
    };

    const placed = placeQueue(patch, [queued("AX1", 8), queued("AX1", 16)], [1]);

    expect(universesWithoutOutput(patch, placed, nodes)).toEqual([1]);
  });
});

describe("groups in the patch", () => {
  // @req US-133, FR-310
  it("adds into the group that all selected fixtures share, otherwise into no group", () => {
    const patch = show(
      [fixture(1, "A", 1, 1, 1), fixture(2, "B", 1, 2, 1), fixture(3, "C", 1, 3, 1)],
      [
        { name: "Front", fixtures: [1, 2] },
        { name: "Back", fixtures: [3] },
      ],
    );

    expect(selectionGroup(patch, [1, 2])).toBe("Front");
    expect(selectionGroup(patch, [2, 3])).toBeNull();
    expect(selectionGroup(patch, [])).toBeNull();
  });

  // @req US-136, FR-319
  it("names a new group with the lowest free number", () => {
    const patch = show(
      [],
      [
        { name: "Group 1", fixtures: [] },
        { name: "Group 3", fixtures: [] },
      ],
    );

    expect(newGroupName(patch)).toBe("Group 2");
    expect(newGroupName(show())).toBe("Group 1");
  });

  // @req US-137, FR-533
  it("gives every group a colour of its own while colours last", () => {
    const patch = show(
      [],
      Array.from({ length: 3 }, (_, i) => ({ name: `G${i}`, fixtures: [] })),
    );
    const colours = patch.groups.map((g) => groupColour(patch, g.name));

    expect(new Set(colours).size).toBe(3);
    expect(GROUP_COLOURS.length).toBeGreaterThanOrEqual(8);
    expect(groupColour(patch, null)).toBe("var(--muted)");
  });

  // @req US-136, FR-313, FR-317, FR-318
  it("moves fixtures into a group in one message; the server takes them out of others", () => {
    const patch = show(
      [fixture(1, "A", 1, 1, 1), fixture(2, "B", 1, 2, 1)],
      [
        { name: "Front", fixtures: [1] },
        { name: "Back", fixtures: [2] },
      ],
    );

    expect(moveMessages(patch, [2], "Front")).toEqual([
      { type: "SetGroupFixtures", name: "Front", fixtures: [1, 2] },
    ]);
  });

  // @req US-136, FR-317, FR-318
  it("removes fixtures from their groups when moved to No group", () => {
    const patch = show(
      [fixture(1, "A", 1, 1, 1), fixture(2, "B", 1, 2, 1), fixture(3, "C", 1, 3, 1)],
      [
        { name: "Front", fixtures: [1, 2] },
        { name: "Back", fixtures: [3] },
      ],
    );

    expect(moveMessages(patch, [2, 3], null)).toEqual([
      { type: "SetGroupFixtures", name: "Front", fixtures: [1] },
      { type: "SetGroupFixtures", name: "Back", fixtures: [] },
    ]);
  });

  // @req US-136, FR-319
  it("makes a new group from fixtures with the next free name", () => {
    const patch = show([fixture(1, "A", 1, 1, 1)], [{ name: "Group 1", fixtures: [] }]);

    expect(moveMessages(patch, [1], { new: true })).toEqual([
      { type: "SaveGroup", name: "Group 2", fixtures: [1] },
    ]);
  });
});

describe("patch tree", () => {
  const patch = () =>
    show(
      [
        fixture(1, "Spot 1", 1, 100, 16),
        fixture(2, "Wash 1", 1, 1, 10),
        fixture(3, "Dim 1", 2, 5, 1),
        fixture(4, "Dim 2", 2, 5, 1),
        fixture(5, "Spot 2", 1, 110, 16),
      ],
      [{ name: "Front", fixtures: [1, 2, 5] }],
    );

  // @req US-134, FR-314
  it("lists one section per group and No group, fixtures by universe and address", () => {
    const tree = patchTree(patch(), []);

    expect(tree.map((s) => [s.group, s.fixtures.map((f) => f.fixture.name)])).toEqual([
      ["Front", ["Wash 1", "Spot 1", "Spot 2"]],
      [null, ["Dim 1", "Dim 2"]],
    ]);
    expect(tree[0]?.range).toBe("1.1 – 1.125");
    expect(tree[0]?.fixtures[0]?.range).toBe("1.1 – 1.10");
  });

  // @req US-134, FR-320
  it("notes same addresses and overlaps with names and shared channels", () => {
    const tree = patchTree(patch(), []);
    const note = (name: string) =>
      tree.flatMap((s) => s.fixtures).find((f) => f.fixture.name === name)?.note;

    expect(note("Dim 1")).toEqual({ kind: "same", others: ["Dim 2"], shared: 1 });
    expect(note("Spot 1")).toEqual({ kind: "overlap", others: ["Spot 2"], shared: 6 });
    expect(note("Wash 1")).toBeNull();
  });

  // @req US-135, FR-316
  it("counts the selected fixtures of each group", () => {
    const tree = patchTree(patch(), [1, 3]);

    expect(tree.map((s) => s.selected)).toEqual([1, 1]);
  });

  // @req US-135, FR-316
  it("selects the whole group from its header, or deselects it when all are selected", () => {
    expect(toggleGroup(patch(), [3], "Front")).toEqual([3, 1, 2, 5]);
    expect(toggleGroup(patch(), [1, 2, 5, 3], "Front")).toEqual([3]);
    expect(toggleGroup(patch(), [], null)).toEqual([3, 4]);
  });
});

describe("selecting and naming in the patch tree", () => {
  // @req US-135, FR-315
  it("adds a clicked fixture to the selection or takes it out, keeping the others", () => {
    expect(toggleFixture([1, 2], 3)).toEqual([1, 2, 3]);
    expect(toggleFixture([1, 2, 3], 2)).toEqual([1, 3]);
  });

  // @req US-137, FR-531
  it("renames a group with one message; the server renames it everywhere", () => {
    expect(renameGroupMessage("Front", " Front truss ")).toEqual({
      type: "RenameGroup",
      from: "Front",
      to: "Front truss",
    });
    expect(renameGroupMessage("Front", "Front")).toBeNull();
    expect(renameGroupMessage("Front", "  ")).toBeNull();
  });

  // @req US-137, FR-532
  it("deletes a group after the confirmation of FR-056; its fixtures fall to No group", () => {
    const patch = show([fixture(1, "A", 1, 1, 1)], [{ name: "Front", fixtures: [1] }]);
    patch.layouts = [
      {
        name: "Tablet",
        columns: 8,
        rows: 6,
        pages: [
          {
            name: "Show",
            controls: [
              {
                name: "Front fader",
                kind: "Fader",
                x: 1,
                y: 1,
                w: 1,
                h: 1,
                link: { type: "Attribute", attribute: "Intensity", group: "Front" },
              },
            ],
          },
        ],
      },
    ];

    expect(deleteGroupMessages(patch, "Front", false)).toEqual({
      question: 'Group "Front" is used by Front fader. Delete it anyway?',
      messages: [],
    });
    expect(deleteGroupMessages(patch, "Front", true).messages).toEqual([
      { type: "DeleteGroup", name: "Front", confirmed: true },
    ]);
    const after = show([fixture(1, "A", 1, 1, 1)], []);
    expect(patchTree(after, []).map((s) => s.group)).toEqual([null]);
  });
});

describe("removing fixtures", () => {
  // @req US-138, FR-534
  it("names the scenes and controls that use the fixtures", () => {
    const patch = show([fixture(1, "A", 1, 1, 1), fixture(2, "B", 1, 2, 1)]);
    patch.scenes = [
      { name: "Warm", fade_ms: 0, values: [{ fixture: 1, attribute: "Intensity", level: 50 }] },
      { name: "Cold", fade_ms: 0, values: [{ fixture: 2, attribute: "Intensity", level: 50 }] },
    ];

    expect(fixtureUsers(patch, [1])).toEqual(["scene Warm"]);
    expect(removeQuestion(patch, [1])).toBe("A is used by scene Warm. Remove anyway?");
    expect(removeQuestion(show([fixture(1, "A", 1, 1, 1)]), [1])).toBeNull();
  });
});

describe("address overview", () => {
  const patch = () =>
    show(
      [
        fixture(1, "A", 1, 1, 4),
        fixture(2, "B", 1, 3, 4),
        fixture(3, "C", 2, 10, 2, { channels: ["Intensity", "Red"] }),
      ],
      [{ name: "Front", fixtures: [1] }],
    );

  // @req US-139, FR-323
  it("shows 512 cells: free, in the group colour, shared and selected", () => {
    const cells = addressCells(patch(), 1, [2]);

    expect(cells).toHaveLength(512);
    expect(cells[0]).toMatchObject({ address: 1, names: ["A"], shared: false, selected: false });
    expect(cells[0]?.colour).toBe(groupColour(patch(), "Front"));
    expect(cells[2]).toMatchObject({ address: 3, fixtures: [1, 2], shared: true, selected: true });
    expect(cells[10]).toMatchObject({ address: 11, fixtures: [], colour: null });
  });

  // @req US-139, FR-325
  it("selects exactly the fixtures that use a clicked address", () => {
    const cells = addressCells(patch(), 1, []);

    const [first, , , fourth] = cells;
    expect(first && cellSelection(first)).toEqual([1]);
    expect(fourth && cellSelection(fourth)).toEqual([1, 2]);
  });

  // @req US-139, FR-324
  it("offers universe 1 and every used universe with its number of used addresses", () => {
    expect(universeTabs(patch())).toEqual([
      { universe: 1, used: 6 },
      { universe: 2, used: 2 },
    ]);
    expect(universeTabs(show())).toEqual([{ universe: 1, used: 0 }]);
  });

  // @req US-139, FR-326
  it("lists the fixtures of a universe by address with their channels", () => {
    const list = universeFixtures(patch(), 2);

    expect(list.map((f) => [f.fixture.name, f.range])).toEqual([["C", "2.10 – 2.11"]]);
    const c = patch().fixtures.find((f) => f.name === "C");
    expect(c && channelList(c)).toEqual([
      { address: 10, function: "Intensity" },
      { address: 11, function: "Red" },
    ]);
  });
});

describe("property panel", () => {
  const head = (id: number, name: string, address: number, extra: Partial<FixtureState> = {}) =>
    fixture(id, name, 1, address, 2, { channels: ["Pan", "Tilt"], ...extra });

  // @req US-140, FR-327
  it("shows shared values and marks differing ones, with movement only if all have pan and tilt", () => {
    const patch = show(
      [
        head(1, "Spot 1", 1),
        head(2, "Spot 2", 3, { invert_pan: true }),
        fixture(3, "Dim", 1, 9, 1),
      ],
      [{ name: "Front", fixtures: [1, 2] }],
    );

    const both = panelSettings(patch, [1, 2]);
    expect(both.name).toEqual({ same: false });
    expect(both.universe).toEqual({ same: true, value: 1 });
    expect(both.group).toEqual({ same: true, value: "Front" });
    expect(both.movement?.invertPan).toEqual({ same: false });
    expect(both.movement?.swap).toEqual({ same: true, value: false });
    expect(panelSettings(patch, [1, 3]).movement).toBeNull();
  });

  // @req US-140, FR-328
  it("applies only the fields the operator changed", () => {
    const patch = show(
      [head(1, "Spot 1", 1), head(2, "Spot 2", 3)],
      [{ name: "Front", fixtures: [1] }],
    );
    const initial = panelSettings(patch, [1, 2]);

    const changes = panelChanges(initial, { group: "Front" });

    expect(changes.edit).toBeNull();
    expect(panelMessages(patch, [1, 2], changes)).toEqual([
      { type: "SetGroupFixtures", name: "Front", fixtures: [1, 2] },
    ]);
  });

  // @req US-140, FR-328
  it("leaves fields shown as Differs as they are when other fields change", () => {
    const patch = show([head(1, "Spot 1", 1), head(2, "Spot 2", 3)]);
    const initial = panelSettings(patch, [1, 2]);

    const changes = panelChanges(initial, { universe: 2, invertTilt: true });

    expect(changes.edit).toEqual({
      name: null,
      mode: null,
      universe: 2,
      addresses: null,
      invert_tilt: true,
    });
    expect(changes.group).toBeUndefined();
  });

  // @req US-140, FR-329
  it("warns about the range, fixtures outside the selection and the end of the universe", () => {
    const patch = show([
      fixture(1, "A", 1, 1, 8),
      fixture(2, "B", 1, 9, 8),
      fixture(3, "C", 1, 20, 8),
    ]);

    expect(addressWarning(patch, [1, 2], 1, 10, 0)).toEqual({
      range: "1.10 – 1.25",
      others: ["C"],
      beyond: false,
    });
    expect(addressWarning(patch, [1, 2], 1, 500, 0).beyond).toBe(true);
    expect(addressWarning(patch, [1, 2], 1, 1, 0).others).toEqual([]);
  });
});
