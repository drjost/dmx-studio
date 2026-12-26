// The warning about flashing effects next to an instance and the test
// preview (US-606), and the messages about refused definitions (US-607).
import { describe, expect, it } from "vitest";
import editorRaw from "../src/effects/DefinitionEditor.svelte?raw";
import dialogRaw from "../src/effects/InstanceDialog.svelte?raw";
import phoneRaw from "../src/phone/PhoneEffects.svelte?raw";
import screenRaw from "../src/screens/EffectsScreen.svelte?raw";
import { FLASH_WARNING, instancesOf, phoneCards } from "../src/lib/effects";
import type { State } from "../src/protocol/State";

const show = {
  effects: {
    definitions: [{ name: "Strobe", inputs: [], steps: [], outputs: [] }],
    instances: [
      { name: "Fast", definition: "Strobe", targets: [{ type: "Group", group: "Front" }] },
      { name: "Slow", definition: "Strobe", targets: [{ type: "Group", group: "Front" }] },
    ],
  },
  running_effects: ["Fast", "Slow"],
  flashing_effects: ["Fast"],
} as unknown as State;

describe("warnings about flashing effects", () => {
  // @req US-606, FR-838
  it("names photosensitive people", () => {
    expect(FLASH_WARNING).toContain("photosensitive");
  });

  // @req US-606, FR-838
  it("marks the flashing instance wherever instances are listed", () => {
    expect(instancesOf(show, "Strobe").map((u) => u.flashing)).toEqual([true, false]);
    expect(phoneCards(show).map((c) => c.flashing)).toEqual([true, false]);
    // The strip of running effects names them from the state itself.
    expect(screenRaw).toContain("flashing_effects");
  });

  // @req US-606, FR-838
  it("shows the warning next to the instances and the preview", () => {
    for (const source of [editorRaw, dialogRaw, phoneRaw, screenRaw]) {
      expect(source).toContain("FLASH_WARNING");
    }
    expect(editorRaw).toContain("report?.flashing");
  });

  // @req US-607, NFR-072
  it("shows the messages about refused definitions", () => {
    expect(screenRaw).toContain("refused_effects");
    expect(phoneRaw).toContain("refused_effects");
  });
});
