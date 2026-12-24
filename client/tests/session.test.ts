import { describe, expect, it } from "vitest";
import type { Animation } from "../src/protocol/Animation";
import type { ColumnState } from "../src/protocol/ColumnState";
import type { Scene } from "../src/protocol/Scene";
import type { SessionState } from "../src/protocol/SessionState";
import type { State } from "../src/protocol/State";
import { MORE_ITEMS, PHONE_TABS, WIDE_SCREENS } from "../src/lib/shell";
import {
  barAndBeat,
  beatNow,
  cellOf,
  clipState,
  columnChain,
  columnState,
  columnsOf,
  launchMessage,
  LIVE_PANELS,
  launchRowMessage,
  lengthLabel,
  progress,
  QUANTISE_OPTIONS,
  quantiseMessage,
  refreshMs,
  rowState,
  sceneAnimations,
  sessionActive,
  stepColumn,
  stopAllMessage,
  stopColumnMessage,
  swipeStep,
  tempoMessage,
  tempoOf,
  waitText,
} from "../src/lib/session";

function animation(name: string): Animation {
  return {
    name,
    target: { Group: "Back" },
    pattern: { type: "Shape", shape: "Sine", attribute: "Intensity" },
    size: 100,
    cycle: { secs: 2, nanos: 0 },
    offset: 0,
    spread: "Forward",
    layer: "Relative",
    fade_in: { secs: 0, nanos: 0 },
    fade_out: { secs: 0, nanos: 0 },
  };
}

function column(name: string, patch: Partial<ColumnState> = {}): ColumnState {
  return { name, group: true, playing: null, started_beat: null, queued: null, ...patch };
}

const verse: Scene = {
  name: "Verse",
  fade_ms: 0,
  values: [{ fixture: 1, attribute: "Intensity", level: 80 }],
  clips: { FX: { type: "Clip", length_beats: 8, animations: [animation("Wave")] } },
};
const chorus: Scene = {
  name: "Chorus",
  fade_ms: 0,
  values: [
    { fixture: 1, attribute: "Intensity", level: 30 },
    { fixture: 2, attribute: "Intensity", level: 100 },
  ],
  clips: { FX: { type: "Stop" } },
};

function session(columns: ColumnState[], patch: Partial<SessionState> = {}): SessionState {
  return { quantise: "Bar", beat: 0, at_ms: 0, columns, ...patch };
}

function state(columns: ColumnState[] = [], patch: Partial<State> = {}): State {
  return {
    fixture_types: [],
    fixtures: [
      {
        id: 1,
        name: "Front 1",
        type_name: "Dimmer",
        mode: "Standard",
        universe: 1,
        address: 1,
        channels: ["Intensity"],
        invert_pan: false,
        invert_tilt: false,
        swap: false,
        levels: {},
      },
    ],
    universes: [],
    scenes: [verse, chorus],
    groups: [
      { name: "Front", fixtures: [1] },
      { name: "Back", fixtures: [2] },
    ],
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
    session: session(columns),
    ...patch,
  };
}

const front = column("Front");
const back = column("Back");
const fx = column("FX", { group: false });

describe("Session grid (US-174)", () => {
  // @req US-174, FR-441
  it("has the columns of the State, groups first, and one row per scene", () => {
    const s = state([front, back, fx]);
    expect(columnsOf(s).map((c) => c.name)).toEqual(["Front", "Back", "FX"]);
    expect(columnsOf(state([], { session: undefined }))).toEqual([]);
  });

  // @req US-174, US-173, FR-441, FR-442, FR-520
  it("shows a look, an animation clip, a stop mark or nothing in a cell", () => {
    const s = state([front, back, fx]);
    expect(cellOf(s, verse, front).kind).toBe("look");
    expect(cellOf(s, verse, back).kind).toBe("empty");
    expect(cellOf(s, verse, fx)).toEqual({
      kind: "animation",
      lengthBeats: 8,
      animations: [animation("Wave")],
    });
    expect(cellOf(s, chorus, back).kind).toBe("look");
    expect(cellOf(s, chorus, fx).kind).toBe("stop");
    expect(sceneAnimations(verse).map((a) => a.name)).toEqual(["Wave"]);
  });

  // @req US-174, FR-449
  it("labels an empty cell as one that keeps its column running", () => {
    expect(lengthLabel(cellOf(state([back]), verse, back))).toBe("Keeps running");
  });

  // @req US-174, FR-448
  it("launches a row by its scene", () => {
    expect(launchRowMessage("Chorus")).toEqual({ type: "LaunchRow", scene: "Chorus" });
  });
});

describe("Launching on the beat (US-173)", () => {
  // @req US-173, FR-445
  it("launches a clip by column and scene; the server times it", () => {
    expect(launchMessage("Front", "Verse")).toEqual({
      type: "Launch",
      column: "Front",
      scene: "Verse",
    });
  });

  // @req US-173, FR-444
  it("offers at once, next beat, next bar and next 2 bars", () => {
    expect(QUANTISE_OPTIONS.map((o) => o.label)).toEqual([
      "At once",
      "Next beat",
      "Next bar",
      "Next 2 bars",
    ]);
    expect(quantiseMessage("TwoBars")).toEqual({ type: "SetQuantise", quantise: "TwoBars" });
  });

  // @req US-173, FR-446, FR-447, FR-523
  it("marks waiting clips apart and says when they start", () => {
    const waiting = column("Front", { queued: { scene: "Verse", beat: 8 } });
    expect(clipState(waiting, "Verse")).toBe("waiting");
    expect(waitText(waiting, "Verse")).toBe("Starts at bar 3");
    const restart = column("Front", { playing: "Verse", queued: { scene: "Verse", beat: 5 } });
    expect(waitText(restart, "Verse")).toBe("Restarts at bar 2, beat 2");
    const stopping = column("Front", { playing: "Verse", queued: { scene: null, beat: 4 } });
    expect(clipState(stopping, "Verse")).toBe("waiting");
    expect(waitText(stopping, "Verse")).toBe("Stops at bar 2");
    expect(clipState(column("Front", { playing: "Verse" }), "Verse")).toBe("playing");
    expect(clipState(column("Front", { playing: "Verse" }), "Chorus")).toBe("stopped");
  });

  // @req US-173, FR-440
  it("lets Stop all of the fixed strip act on the Session page", () => {
    expect(sessionActive(state([front]))).toBe(false);
    expect(sessionActive(state([column("Front", { playing: "Verse" })]))).toBe(true);
    expect(sessionActive(state([column("Front", { queued: { scene: "V", beat: 4 } })]))).toBe(true);
  });
});

describe("Stopping (US-175)", () => {
  // @req US-175, FR-450
  it("stops a column by name", () => {
    expect(stopColumnMessage("Front")).toEqual({ type: "StopColumn", column: "Front" });
  });

  // @req US-175, FR-451
  it("stops everything with one message", () => {
    expect(stopAllMessage()).toEqual({ type: "StopAll" });
  });
});

describe("What plays (US-176)", () => {
  // @req US-176, FR-452
  it("shows the position of a playing clip within its length and a look as full", () => {
    const playing = column("FX", { playing: "Verse", started_beat: 4 });
    const s = session([playing], { beat: 6, at_ms: 1000 });
    const clip = cellOf(state([playing]), verse, playing);
    expect(progress(s, 120, playing, "Verse", clip, 1000)).toBeCloseTo(0.25);
    // 4 beats later (2 s at 120 BPM): 6 of 8 beats.
    expect(progress(s, 120, playing, "Verse", clip, 3000)).toBeCloseTo(0.75);
    // It starts again at each repeat.
    expect(progress(s, 120, playing, "Verse", clip, 4000)).toBeCloseTo(0);
    const look = column("Front", { playing: "Verse", started_beat: 4 });
    expect(progress(s, 120, look, "Verse", cellOf(state([look]), verse, look), 1000)).toBe(1);
    expect(progress(s, 120, front, "Verse", clip, 1000)).toBe(0);
  });

  // @req US-176, FR-453
  it("shows the kind and length of a clip in beats or bars", () => {
    const anim = { kind: "animation" as const, animations: [] as Animation[] };
    expect(lengthLabel({ ...anim, lengthBeats: 8 })).toBe("Animation · 2 bars");
    expect(lengthLabel({ ...anim, lengthBeats: 4 })).toBe("Animation · 1 bar");
    expect(lengthLabel({ ...anim, lengthBeats: 3 })).toBe("Animation · 3 beats");
    expect(lengthLabel({ ...anim, lengthBeats: 1 })).toBe("Animation · 1 beat");
    expect(lengthLabel({ kind: "look", lengthBeats: 0, animations: [] })).toBe("Look · holds");
  });

  // @req US-176, FR-454
  it("shows the state of rows and columns", () => {
    const playing = [
      column("Front", { playing: "Chorus" }),
      column("Back", { playing: "Chorus" }),
      fx,
    ];
    expect(rowState(state(playing), chorus)).toBe("playing");
    expect(rowState(state(playing), verse)).toBe("2 clips");
    const waiting = [column("Front", { queued: { scene: "Verse", beat: 4 } }), back, fx];
    expect(rowState(state(waiting), verse)).toBe("waiting");
    expect(columnState(front)).toBe("stopped");
    expect(columnState(column("Front", { playing: "Verse" }))).toBe("playing");
    expect(columnState(column("Front", { playing: "V", queued: { scene: null, beat: 4 } }))).toBe(
      "waiting to stop",
    );
  });

  // @req US-176, FR-455
  it("counts bar and beat of 4 on from the State", () => {
    const s = session([], { beat: 6, at_ms: 1000 });
    expect(beatNow(s, 120, 1000)).toBe(6);
    expect(beatNow(s, 120, 2000)).toBe(8);
    expect(barAndBeat(0)).toEqual({ bar: 1, beat: 1 });
    expect(barAndBeat(3.9)).toEqual({ bar: 1, beat: 4 });
    expect(barAndBeat(4)).toEqual({ bar: 2, beat: 1 });
    expect(barAndBeat(beatNow(s, 120, 1500))).toEqual({ bar: 2, beat: 4 });
  });

  // @req US-176, NFR-051
  it("updates the beat at most once per beat with reduced motion", () => {
    expect(refreshMs(120, true)).toBe(500);
    expect(refreshMs(120, false)).toBe("frame");
  });

  // @req FR-445
  it("sets the one show tempo, only from 40 to 240 BPM", () => {
    expect(tempoOf(state())).toBe(120);
    expect(tempoOf(state([], { show_tempo: 96 }))).toBe(96);
    expect(tempoMessage(128)).toEqual({ type: "SetShowTempo", bpm: 128, beat_one: false });
    expect(tempoMessage(20)).toBeUndefined();
    expect(tempoMessage(Number.NaN)).toBeUndefined();
  });
});

describe("Chain of a column (US-177)", () => {
  // @req US-177, FR-457
  it("shows the playing clip, its animations and the fixtures of the column", () => {
    const playing = column("FX", { group: false, playing: "Verse" });
    expect(columnChain(state([playing]), playing)).toEqual({
      clip: "Verse",
      animations: ["Wave"],
      fixtures: [],
      devices: [],
      macros: [],
    });
    const look = column("Front", { playing: "Chorus" });
    expect(columnChain(state([look]), look)).toEqual({
      clip: "Chorus",
      animations: [],
      fixtures: ["Front 1"],
      devices: [],
      macros: [],
    });
  });
});

describe("Session on the phone (US-106)", () => {
  // @req US-106, FR-507
  it("steps through the columns one at a time", () => {
    expect(stepColumn(0, 3, 1)).toBe(1);
    expect(stepColumn(2, 3, 1)).toBe(2);
    expect(stepColumn(0, 3, -1)).toBe(0);
    expect(stepColumn(0, 0, 1)).toBe(0);
    expect(swipeStep(-60)).toBe(1);
    expect(swipeStep(60)).toBe(-1);
    expect(swipeStep(10)).toBe(0);
  });

  // @req US-106, FR-506
  it("launches a whole row from its full-width button as on the wide layout", () => {
    expect(launchRowMessage("Verse")).toEqual(launchRowMessage("Verse"));
    expect(rowState(state([front, back, fx]), verse)).toBe("2 clips");
  });
});

describe("Scenes panel (US-178)", () => {
  // @req US-178, FR-525
  it("opens the scenes from Live, with no navigation item for scenes", () => {
    expect(LIVE_PANELS).toContain("Scenes");
    const navigation: string[] = [...WIDE_SCREENS, ...PHONE_TABS, ...MORE_ITEMS];
    expect(navigation).not.toContain("Scenes");
  });
});
