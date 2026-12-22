import { describe, expect, it } from "vitest";
import type { Scene } from "../src/protocol/Scene";
import {
  deleteSceneMessage,
  overwrites,
  recallSceneMessage,
  renameSceneMessage,
  saveError,
  saveSceneMessage,
} from "../src/lib/scenes";

const scenes: Scene[] = [
  { name: "Ballad", fade_ms: 2000, values: [{ fixture: 1, attribute: "Intensity", level: 80 }] },
];

describe("saving a scene", () => {
  // @req US-006, FR-012
  it("builds the message with the trimmed name, the selection and the fade time", () => {
    expect(saveSceneMessage("  Ballad ", [1, 3], 2.5)).toEqual({
      type: "SaveScene",
      name: "Ballad",
      fixtures: [1, 3],
      fade_ms: 2500,
    });
  });

  // @req FR-012
  it("asks for a name and for selected fixtures", () => {
    expect(saveError("  ", [1])).toMatch(/name/i);
    expect(saveError("Ballad", [])).toMatch(/fixture/i);
    expect(saveError("Ballad", [1])).toBeNull();
  });

  // @req US-006, FR-015
  it("knows when saving replaces an existing scene", () => {
    expect(overwrites(" Ballad ", scenes)).toBe(true);
    expect(overwrites("Finale", scenes)).toBe(false);
  });
});

describe("maintaining scenes", () => {
  // @req US-006, FR-015
  it("builds the messages that rename and delete a scene", () => {
    expect(renameSceneMessage("Ballad", " Finale ")).toEqual({
      type: "RenameScene",
      from: "Ballad",
      to: "Finale",
    });
    expect(deleteSceneMessage("Ballad")).toEqual({ type: "DeleteScene", name: "Ballad" });
  });
});

describe("recalling a scene", () => {
  // @req US-007, FR-013
  it("builds the message that recalls a scene", () => {
    expect(recallSceneMessage("Ballad")).toEqual({ type: "RecallScene", name: "Ballad" });
  });
});
