import { describe, expect, it } from "vitest";
import { clampTempo, createShowTap, tapTempoMessage, tempoText } from "../src/lib/tempo";

describe("one show tempo by tapping", () => {
  // @req US-155, FR-381
  it("sets the tempo to the mean of the last 4 intervals", () => {
    const tap = createShowTap();
    const results = [0, 500, 1000, 1500, 2000, 2400].map((at) => tap.tap(at));

    expect(results[1]?.bpm).toBeCloseTo(120);
    expect(results[4]?.bpm).toBeCloseTo(120);
    // last 4 intervals: 500, 500, 500, 400 → mean 475 ms
    expect(results[5]?.bpm).toBeCloseTo(60 / 0.475);
  });

  // @req US-155, FR-381
  it("needs at least two taps and marks beat 1 on the first tap of a count", () => {
    const tap = createShowTap();

    expect(tap.tap(0)).toEqual({ bpm: null, beatOne: true });
    expect(tap.tap(600)).toEqual({ bpm: 100, beatOne: false });
  });

  // @req US-155, FR-381
  it("starts a new count after a pause of more than 2 seconds", () => {
    const tap = createShowTap();
    tap.tap(0);
    tap.tap(500);

    expect(tap.tap(3000)).toEqual({ bpm: null, beatOne: true });
    expect(tap.tap(3400)?.bpm).toBeCloseTo(150);
  });

  // @req US-155, FR-381
  it("keeps the tempo from 40 to 240 beats per minute", () => {
    expect(clampTempo(20)).toBe(40);
    expect(clampTempo(300)).toBe(240);
    const tap = createShowTap();
    tap.tap(0);
    expect(tap.tap(100)?.bpm).toBe(240);
  });

  // @req US-155, US-103, FR-381, FR-503
  it("sends beat 1 with the current tempo and later taps with the new tempo", () => {
    expect(tapTempoMessage({ bpm: null, beatOne: true }, 128)).toEqual({
      type: "SetShowTempo",
      bpm: 128,
      beat_one: true,
    });
    expect(tapTempoMessage({ bpm: 99.96, beatOne: false }, 128)).toEqual({
      type: "SetShowTempo",
      bpm: 100,
      beat_one: false,
    });
  });

  // @req US-155, FR-381
  it("shows the tempo in beats per minute", () => {
    expect(tempoText(127.6)).toBe("128 BPM");
    expect(tempoText(undefined)).toBe("120 BPM");
  });
});
