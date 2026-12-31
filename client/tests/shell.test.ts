import { describe, expect, it } from "vitest";
import type { State } from "../src/protocol/State";
import {
  blackoutMessage,
  frame,
  freezeMessage,
  grandMasterMessage,
  layoutFor,
  MORE_ITEMS,
  moreTarget,
  notices,
  OUTPUT_TARGET,
  outputState,
  outputStateShort,
  panelMode,
  PHONE_TABS,
  runningCount,
  SHOW_MENU,
  stopAllMessages,
  tabPlacement,
  WIDE_SCREENS,
} from "../src/lib/shell";

function state(patch: Partial<State> = {}): State {
  return {
    fixture_types: [],
    fixtures: [],
    universes: [],
    scenes: [],
    groups: [],
    palettes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    located: [],
    layouts: [],
    grand_master: 100,
    ...patch,
  };
}

describe("phone and wide layout", () => {
  // @req US-103, FR-500
  it("shows the phone layout below 1024 pixels, also on a tablet held upright", () => {
    expect(layoutFor(390)).toBe("phone");
    expect(layoutFor(820)).toBe("phone");
    expect(layoutFor(1023)).toBe("phone");
  });

  // @req US-104, FR-501
  it("shows the wide layout from 1024 pixels, whatever the input device", () => {
    expect(layoutFor(1024)).toBe("wide");
    expect(layoutFor(1180)).toBe("wide");
    expect(layoutFor(1440)).toBe("wide");
  });

  // @req US-103, FR-500
  it("offers the four tabs Live, Channels, Setup and More on the phone", () => {
    expect(PHONE_TABS).toEqual(["Live", "Channels", "Setup", "More"]);
  });

  // @req US-104, FR-501
  it("offers the screens Setup, Live, Channels, Signal flow and Effects on wide screens", () => {
    expect(WIDE_SCREENS).toEqual(["Setup", "Live", "Channels", "Signal flow", "Effects"]);
  });

  // @req US-104, FR-502
  it("shows side panels as drawers from 1024 to 1279 pixels and beside the workspace from 1280", () => {
    expect(panelMode(390)).toBe("sheet");
    expect(panelMode(1024)).toBe("drawer");
    expect(panelMode(1180)).toBe("drawer");
    expect(panelMode(1279)).toBe("drawer");
    expect(panelMode(1280)).toBe("side");
    expect(panelMode(1440)).toBe("side");
  });
});

describe("tabs and masters", () => {
  // @req US-103, FR-503, NFR-012
  it("puts the tabs at the bottom and the masters bar above them on an upright phone", () => {
    expect(frame(360, 640, "Live")).toEqual({ layout: "phone", tabs: "bottom", masters: "bar" });
    expect(frame(390, 844, "Setup")).toEqual({ layout: "phone", tabs: "bottom", masters: "bar" });
  });

  // @req US-103, FR-552, NFR-012
  it("puts the tabs in a left rail and the masters on the right edge of a sideways phone", () => {
    expect(frame(844, 390, "Live")).toEqual({ layout: "phone", tabs: "rail", masters: "right" });
    expect(frame(640, 360, "Channels")).toEqual({
      layout: "phone",
      tabs: "rail",
      masters: "right",
    });
  });

  // @req US-104, FR-553
  it("shows the masters in the top bar on every wide screen but Live, where the strip holds them", () => {
    for (const screen of ["Setup", "Channels", "Signal flow", "Effects"] as const) {
      expect(frame(1180, 820, screen)).toEqual({ layout: "wide", tabs: "top", masters: "top" });
    }
    expect(frame(1440, 900, "Live")).toEqual({ layout: "wide", tabs: "top", masters: "strip" });
  });

  // @req NFR-012
  it("keeps the tab placement of upright and sideways screens", () => {
    expect(tabPlacement(360, 640)).toBe("bottom");
    expect(tabPlacement(640, 360)).toBe("rail");
  });
});

describe("output state and running effects", () => {
  // @req US-104, FR-553
  it("names the output state and the number of universes sent", () => {
    const route = { type: "ArtNet", ip: "10.0.0.2", universe: 0 } as unknown;
    const on = state({
      universes: [
        { universe: 1, route },
        { universe: 2, route },
        { universe: 3, route: null },
      ] as unknown as State["universes"],
    });

    expect(outputState(on)).toBe("Output on · 2 universes");
    expect(outputState(state({ universes: [{ universe: 1, route }] as never }))).toBe(
      "Output on · 1 universe",
    );
    expect(outputState(state({ output_enabled: false }))).toBe("Output off");
  });

  // @req US-104, FR-553, FR-991
  it("counts the running effect instances", () => {
    expect(runningCount(state())).toBe(0);
    expect(runningCount(state({ running_effects: ["Chase", "Wave"] }))).toBe(2);
  });

  // @req US-103, FR-503, FR-991
  it("stops every running effect instance with Stop all", () => {
    expect(stopAllMessages(state({ running_effects: ["Chase", "Wave"] }))).toEqual([
      { type: "StopAllEffects" },
    ]);
    expect(stopAllMessages(state())).toEqual([]);
  });

  // @req FR-225
  it("says what an older project file lost when it was read", () => {
    const load_messages = ["Left out 2 animation(s): effects take their place."];
    expect(notices(state({ load_messages }))).toEqual([{ kind: "load", text: load_messages[0] }]);
  });
});

describe("show-name menu and More", () => {
  // @req US-104, FR-526
  it("offers Projects and Settings at the show name; the output state opens Settings > Output", () => {
    expect(SHOW_MENU).toEqual(["Projects", "Settings"]);
    expect(OUTPUT_TARGET).toEqual({ view: "Settings", section: "Output" });
  });

  // @req US-108, FR-511, FR-526
  it("offers every other screen under More on the phone", () => {
    expect(MORE_ITEMS).toEqual([
      "Signal flow",
      "Effects",
      "Page editor",
      "Fixture library",
      "Projects",
      "Settings",
    ]);
  });

  // @req US-108, FR-511
  it("shows the screen chosen under More in the wide layout", () => {
    expect(moreTarget("Effects")).toEqual({ view: "Effects", wide: true });
    expect(moreTarget("Signal flow")).toEqual({ view: "Signal flow", wide: true });
    expect(moreTarget("Page editor")).toEqual({ view: "Live", wide: true });
    expect(moreTarget("Fixture library")).toEqual({ view: "Setup", wide: true });
    expect(moreTarget("Settings")).toEqual({ view: "Settings", wide: true });
  });
});

describe("safety bar", () => {
  // @req US-008, FR-026
  it("the Blackout button activates blackout, and releases it while active", () => {
    expect(blackoutMessage(state())).toEqual({ type: "SetBlackout", active: true });
    expect(blackoutMessage(state({ blackout: true }))).toEqual({
      type: "SetBlackout",
      active: false,
    });
  });

  // @req US-008, FR-028
  it("the Freeze button activates freeze, and releases it while active", () => {
    expect(freezeMessage(state())).toEqual({ type: "SetFreeze", active: true });
    expect(freezeMessage(state({ frozen: true }))).toEqual({ type: "SetFreeze", active: false });
  });

  // @req US-008, FR-026, FR-028, FR-136
  it("shows a notice for each of blackout, freeze and output off, blackout first", () => {
    expect(notices(state({ output_enabled: false }))[0]?.text).toContain("Settings › Output");
    const kinds = notices(state({ blackout: true, frozen: true, output_enabled: false })).map(
      (n) => n.kind,
    );

    expect(kinds).toEqual(["blackout", "output", "freeze"]);
  });

  // @req US-008, FR-026
  it("shows no notice while nothing is held, dark or off", () => {
    expect(notices(state())).toEqual([]);
  });
});

describe("grand master", () => {
  // @req US-090, FR-203
  it("shows the percentage of a lowered grand master, and nothing at 100%", () => {
    const lowered = notices(state({ grand_master: 70 }));

    expect(lowered.map((n) => n.kind)).toEqual(["grandmaster"]);
    expect(lowered[0]?.text).toContain("70%");
    expect(notices(state({ grand_master: 100 }))).toEqual([]);
  });

  // @req US-090, FR-202
  it("sets the grand master to a percentage from 0 to 100", () => {
    expect(grandMasterMessage(50)).toEqual({ type: "SetGrandMaster", level: 50 });
    expect(grandMasterMessage(-5)).toEqual({ type: "SetGrandMaster", level: 0 });
    expect(grandMasterMessage(130)).toEqual({ type: "SetGrandMaster", level: 100 });
  });
});

describe("output state in a narrow top bar", () => {
  const sent = { route: {} } as State["universes"][number];

  // @req FR-553
  it("keeps the output count short below 1400 px so the masters fit in the top bar", () => {
    const two = state({ universes: [sent, sent] });
    for (const width of [1024, 1279, 1280, 1311, 1359, 1360, 1366, 1385, 1399]) {
      expect(outputStateShort(two, width)).toBe("On · 2");
    }
    for (const width of [1400, 1440]) {
      expect(outputStateShort(two, width)).toBe("Output on · 2 universes");
    }
    expect(outputState(two)).toBe("Output on · 2 universes");
  });

  // @req FR-553
  it("keeps output off short below 1400 px and full from 1400 px", () => {
    const off = state({ output_enabled: false });
    for (const width of [1280, 1311, 1359, 1360, 1366, 1385, 1399]) {
      expect(outputStateShort(off, width)).toBe("Off");
    }
    for (const width of [1400, 1440]) {
      expect(outputStateShort(off, width)).toBe("Output off");
    }
    expect(outputState(off)).toBe("Output off");
  });

  // @req FR-502, FR-553
  it("keeps side panels beside the workspace from 1280 px", () => {
    for (const width of [1280, 1311, 1359, 1360, 1440]) {
      expect(panelMode(width)).toBe("side");
    }
  });
});
