import { describe, expect, it } from "vitest";
import type { State } from "../src/protocol/State";
import {
  AREAS,
  blackoutMessage,
  freezeMessage,
  grandMasterMessage,
  notices,
  tabPlacement,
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

describe("areas and tabs", () => {
  // @req NFR-012
  it("offers the four areas Play, Programme, Patch and Setup", () => {
    expect(AREAS).toEqual(["Play", "Programme", "Patch", "Setup"]);
  });

  // @req NFR-012
  it("puts the tabs at the bottom on an upright phone of 360 by 640", () => {
    expect(tabPlacement(360, 640)).toBe("bottom");
  });

  // @req NFR-012
  it("puts the tabs in a rail on the left on the same phone held sideways", () => {
    expect(tabPlacement(640, 360)).toBe("rail");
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
  it("shows the percentage of a lowered grand master, and nothing at 100 %", () => {
    const lowered = notices(state({ grand_master: 70 }));

    expect(lowered.map((n) => n.kind)).toEqual(["grandmaster"]);
    expect(lowered[0]?.text).toContain("70 %");
    expect(notices(state({ grand_master: 100 }))).toEqual([]);
  });

  // @req US-090, FR-202
  it("sets the grand master to a percentage from 0 to 100", () => {
    expect(grandMasterMessage(50)).toEqual({ type: "SetGrandMaster", level: 50 });
    expect(grandMasterMessage(-5)).toEqual({ type: "SetGrandMaster", level: 0 });
    expect(grandMasterMessage(130)).toEqual({ type: "SetGrandMaster", level: 100 });
  });
});
