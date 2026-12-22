import { describe, expect, it } from "vitest";
import type { Scene } from "../src/protocol/Scene";
import {
  deleteQuestion,
  fallbackChoice,
  setFallbackMessage,
  setHangOutputMessage,
} from "../src/lib/fallback";

const scenes: Scene[] = [
  { name: "Work light", fade_ms: 0, values: [] },
  { name: "House", fade_ms: 3000, values: [] },
];

describe("choosing the fallback look", () => {
  // @req US-029, FR-069
  it("offers every saved scene", () => {
    expect(fallbackChoice(scenes)).toEqual({ options: ["Work light", "House"], hint: null });
  });

  // @req US-029, FR-069
  it("says that a scene has to be saved first when there is none", () => {
    const choice = fallbackChoice([]);
    expect(choice.options).toEqual([]);
    expect(choice.hint).toMatch(/save a scene/i);
  });

  // @req US-029, FR-069
  it("builds the messages that choose and clear the fallback look", () => {
    expect(setFallbackMessage("Work light")).toEqual({ type: "SetFallback", scene: "Work light" });
    expect(setFallbackMessage(null)).toEqual({ type: "SetFallback", scene: null });
  });
});

describe("deleting a scene", () => {
  // @req US-029, FR-084
  it("warns that the fallback look is deleted with its scene", () => {
    const question = deleteQuestion("Work light", "Work light");
    expect(question).toMatch(/Work light/);
    expect(question).toMatch(/fallback look/i);
  });

  // @req FR-084
  it("asks the plain question for other scenes", () => {
    expect(deleteQuestion("House", "Work light")).not.toMatch(/fallback/i);
  });
});

describe("output on a hang", () => {
  // @req US-030, FR-083
  it("builds the message that chooses zero or the last values", () => {
    expect(setHangOutputMessage("Zero")).toEqual({ type: "SetHangOutput", output: "Zero" });
    expect(setHangOutputMessage("Hold")).toEqual({ type: "SetHangOutput", output: "Hold" });
  });
});
