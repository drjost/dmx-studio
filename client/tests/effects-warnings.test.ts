// The warning about flashing effects next to an instance and the test
// preview (US-606), and the messages about refused definitions (US-607).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import MessageBar from "../src/components/MessageBar.svelte";
import editorRaw from "../src/effects/DefinitionEditor.svelte?raw";
import rowRaw from "../src/effects/InstanceRow.svelte?raw";
import phoneRaw from "../src/phone/PhoneEffects.svelte?raw";
import { FLASH_WARNING, instancesOf, phoneRows } from "../src/lib/effects";
import { messages, states } from "../src/lib/messages.svelte";
import type { State } from "../src/protocol/State";
import { show as fixtureShow } from "./fixtures/show";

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

// Without fixtures no universe misses a node, so only the effect states hold.
const rig = (patch: Partial<State> = {}) => fixtureShow({ fixtures: [], ...patch });

let mounted: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  messages.reset();
  document.body.innerHTML = "";
});

/** Read current states in the wide message bar or the phone notification history. */
function noticeText(layout: "wide" | "phone", patch: Partial<State>): string {
  messages.reset();
  messages.setStates(states(rig(patch)));
  mounted = mount(MessageBar, { target: document.body, props: { layout } });
  flushSync();
  const region = document.querySelector('[role="region"][aria-label="Messages"]');
  if (layout === "wide") return region?.textContent ?? "";
  expect(region?.hasAttribute("hidden")).toBe(true);
  messages.openHistory();
  flushSync();
  return document.querySelector('[role="dialog"][aria-label="History"]')?.textContent ?? "";
}

describe("warnings about flashing effects", () => {
  // @req US-606, FR-838
  it("names photosensitive people", () => {
    expect(FLASH_WARNING).toContain("photosensitive");
  });

  // @req US-606, FR-838, FR-1616
  it("marks the flashing instance wherever instances are listed", () => {
    expect(instancesOf(show, "Strobe").map((u) => u.flashing)).toEqual([true, false]);
    expect(phoneRows(show).map((c) => c.flashing)).toEqual([true, false]);
    // The notification names the flashing instances; no button belongs to it.
    const found = states(rig({ flashing_effects: ["Fast"] }));
    expect(found).toEqual([
      expect.objectContaining({
        id: "flashing",
        text: `Fast: ${FLASH_WARNING}`,
        sign: "Flash warning",
        emergency: false,
        names: ["Fast"],
      }),
    ]);
    expect(found[0]?.action).toBeUndefined();
    expect(states(rig())).toEqual([]);
  });

  // @req US-606, FR-838, FR-1616, FR-1636
  it.each(["wide", "phone"] as const)("shows the flash warning in %s notifications", (layout) => {
    expect(noticeText(layout, { flashing_effects: ["Fast"] })).toContain(`Fast: ${FLASH_WARNING}`);
  });

  // @req US-606, FR-838
  it("shows the warning next to the instances and the preview", () => {
    for (const source of [editorRaw, rowRaw, phoneRaw]) {
      expect(source).toContain("FLASH_WARNING");
    }
    expect(editorRaw).toContain("report?.flashing");
  });

  // @req US-607, NFR-072, FR-1616
  it("shows the messages about refused definitions", () => {
    const refused = ["Effect “Broken” refused: 17 steps.", "Effect “Loop” refused: a loop."];
    const found = states(rig({ refused_effects: refused }));
    expect(found).toEqual([
      expect.objectContaining({
        id: "refused",
        text: refused.join(" "),
        sign: "Refused effects",
        emergency: false,
        names: refused,
      }),
    ]);
    expect(found[0]?.action).toBeUndefined();
  });

  // @req US-607, NFR-072, FR-1616, FR-1636
  it.each(["wide", "phone"] as const)("shows the refused effects in %s notifications", (layout) => {
    const refused = ["Effect “Broken” refused: 17 steps."];
    expect(noticeText(layout, { refused_effects: refused })).toContain(refused[0]);
  });
});
