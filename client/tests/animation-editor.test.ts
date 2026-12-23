import { describe, expect, it } from "vitest";
import {
  createTapTempo,
  cycleFromBpm,
  flashWarning,
  fromPreset,
  PRESETS,
  speedText,
  type Animation,
} from "../src/lib/animations";

function anim(patch: Partial<Animation> = {}): Animation {
  return {
    id: 1,
    name: "Strobe",
    group: "Front wash",
    kind: "intensity",
    shape: "square",
    steps: [],
    size: 100,
    cycle: 1,
    spread: 0,
    order: "forward",
    mode: "relative",
    fadeIn: 0.5,
    fadeOut: 0.5,
    running: true,
    ...patch,
  };
}

describe("flashing light", () => {
  // @req US-011, US-047, FR-043
  it("warns about photosensitive seizures at 4 flashes per second", () => {
    expect(flashWarning(anim({ cycle: 0.25 }))).toBe(true);
  });

  // @req FR-043
  it("warns for a colour animation above 3 flashes per second", () => {
    expect(flashWarning(anim({ kind: "colour", cycle: 0.2 }))).toBe(true);
  });

  // @req FR-043
  it("does not warn at 3 flashes per second or slower, nor for movement", () => {
    const warnings = [
      flashWarning(anim({ cycle: 1 / 3 })),
      flashWarning(anim({ cycle: 0.5 })),
      flashWarning(anim({ kind: "move", shape: "circle", cycle: 0.2 })),
    ];
    // The fast intensity case shows that the function warns at all.
    expect([flashWarning(anim({ cycle: 0.2 })), ...warnings]).toEqual([true, false, false, false]);
  });
});

describe("speed", () => {
  // @req US-042, FR-104
  it("shows a cycle time of 2 seconds as 2.0 s and 30 BPM", () => {
    expect(speedText(2)).toEqual({ seconds: "2.0 s", bpm: "30 BPM" });
  });

  // @req US-042, FR-104
  it("turns 120 BPM into a cycle time of 0.5 s", () => {
    const cycle = cycleFromBpm(120);

    expect(cycle).toBeCloseTo(0.5);
    expect(speedText(cycle)).toEqual({ seconds: "0.5 s", bpm: "120 BPM" });
  });

  // @req US-042, FR-105
  it("sets the cycle time to the mean interval of 4 taps", () => {
    const tempo = createTapTempo();
    const results = [0, 500, 1000, 1500].map((at) => tempo.tap(at));

    expect(results[3]).toBeCloseTo(0.5);
  });

  // @req FR-105
  it("needs at least two taps", () => {
    const tempo = createTapTempo();

    expect(tempo.tap(0)).toBeNull();
    expect(tempo.tap(600)).toBeCloseTo(0.6);
  });
});

describe("presets", () => {
  // @req US-047, FR-114
  it("offers pulse, chase, rainbow, circle, figure eight, pan sweep, palette steps and strobe", () => {
    expect([...PRESETS]).toEqual([
      "Pulse",
      "Chase",
      "Rainbow",
      "Circle",
      "Figure eight",
      "Pan sweep",
      "Palette steps",
      "Strobe",
    ]);
  });

  // @req US-047, FR-114
  it("creates a stopped animation from the chosen preset on the chosen group", () => {
    const circle = fromPreset("Circle", "Movers", 7);

    expect(circle).toMatchObject({
      id: 7,
      name: "Circle",
      group: "Movers",
      kind: "move",
      shape: "circle",
      running: false,
    });
  });

  // @req US-041, FR-103
  it("makes intensity and movement animations relative and colour animations absolute", () => {
    const modes = Object.fromEntries(
      ["Pulse", "Circle", "Rainbow", "Palette steps"].map((p) => [p, fromPreset(p, "All", 1).mode]),
    );

    expect(modes).toEqual({
      Pulse: "relative",
      Circle: "relative",
      Rainbow: "absolute",
      "Palette steps": "absolute",
    });
  });

  // @req US-046, FR-113
  it("gives a new animation fade-in and fade-out times of 0.5 seconds", () => {
    const pulse = fromPreset("Pulse", "Front wash", 1);

    expect([pulse.fadeIn, pulse.fadeOut]).toEqual([0.5, 0.5]);
  });
});
