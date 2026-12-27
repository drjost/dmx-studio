import { describe, expect, it } from "vitest";
import { deleteSceneMessage, recallSceneMessage, renameSceneMessage } from "../src/lib/scenes";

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
