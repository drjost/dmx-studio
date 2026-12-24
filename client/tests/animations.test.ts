import { beforeEach, describe, expect, it } from "vitest";
import {
  beginEdit,
  canPaste,
  cancelEdit,
  clipboardName,
  copyAnimation,
  createUndo,
  duplicate,
  offerOnSave,
  pasteSettings,
  runningSummary,
  stopAll,
  tapDisplay,
  type Animation,
  type ClipStore,
} from "../src/lib/animations";

function anim(id: number, name: string, patch: Partial<Animation> = {}): Animation {
  return {
    id,
    name,
    group: "Front wash",
    kind: "intensity",
    shape: "sine",
    steps: [],
    size: 100,
    cycle: 2,
    spread: 0,
    order: "forward",
    mode: "relative",
    fadeIn: 0.5,
    fadeOut: 0.5,
    running: false,
    ...patch,
  };
}

/** A clipboard store as one device's `localStorage`. */
function device(): ClipStore {
  const items = new Map<string, string>();
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  };
}

const pulse = anim(1, "Pulse", { running: true, fadeOut: 0.5 });
const circle = anim(2, "Circle", {
  group: "Movers",
  kind: "move",
  shape: "circle",
  cycle: 4,
  running: true,
  fadeOut: 2,
});
const chase = anim(3, "Chase", { group: "Back wash", shape: "square", cycle: 1.6 });

describe("running animations", () => {
  // @req US-057, FR-141
  it("counts the running animations and lists each with its group", () => {
    expect(runningSummary([pulse, circle, chase])).toEqual({
      count: 2,
      items: [
        { id: 1, name: "Pulse", group: "Front wash" },
        { id: 2, name: "Circle", group: "Movers" },
      ],
    });
  });

  // @req US-057, FR-141, FR-142
  it("shows 0 and stops nothing when no animation runs", () => {
    expect(runningSummary([chase]).count).toBe(0);
    expect(stopAll([chase])).toEqual([]);
  });

  // @req US-057, FR-142
  it("stops every running animation with its own fade-out time", () => {
    expect(stopAll([pulse, circle, chase])).toEqual([
      { id: 1, fadeOut: 0.5 },
      { id: 2, fadeOut: 2 },
    ]);
  });
});

describe("cancel in the animation editor", () => {
  // @req US-058, FR-143
  it("restores the previous settings at once without restarting the pattern", () => {
    const session = beginEdit(circle, false);

    const result = cancelEdit(session, { ...circle, cycle: 1 });

    expect(result).toEqual({ restore: circle, keepPhase: true, fadeOut: false, remove: false });
  });

  // @req US-058, FR-143
  it("fades out an animation that was stopped before editing", () => {
    const session = beginEdit(chase, false);

    expect(cancelEdit(session, { ...chase, running: true })).toMatchObject({
      restore: chase,
      fadeOut: true,
      remove: false,
    });
  });

  // @req US-058, FR-143
  it("removes a new animation that was never saved", () => {
    const fresh = anim(9, "Pulse", { running: true });

    expect(cancelEdit(beginEdit(fresh, true), fresh)).toMatchObject({
      restore: null,
      fadeOut: true,
      remove: true,
    });
  });
});

describe("running animations when a scene is saved", () => {
  const running = [pulse, { ...chase, running: true }];

  // @req US-059, FR-144
  it("offers each running animation the scene does not contain, unticked", () => {
    expect(offerOnSave([], running)).toEqual([
      { name: "Pulse", ticked: false },
      { name: "Chase", ticked: false },
    ]);
  });

  // @req US-059, FR-144
  it("does not offer an animation the scene already contains", () => {
    expect(offerOnSave(["Circle"], [circle, pulse])).toEqual([{ name: "Pulse", ticked: false }]);
  });
});

describe("tap control", () => {
  // @req US-060, FR-145
  it("shows the cycle time of its animation and flashes at the start of a cycle", () => {
    expect(tapDisplay(circle, 0.02)).toEqual({ text: "4 s", flash: true });
    expect(tapDisplay(circle, 0.5)).toEqual({ text: "4 s", flash: false });
  });

  // @req US-060, FR-145
  it("shows the new tempo after tapping", () => {
    expect(tapDisplay({ ...circle, cycle: 0.5 }, 0)).toEqual({ text: "0.5 s", flash: true });
  });

  // @req US-060, FR-145
  it("does not flash for an animation that does not run", () => {
    expect(tapDisplay(chase, 0)).toEqual({ text: "1.6 s", flash: false });
  });
});

describe("copy and paste", () => {
  let phone: ClipStore;
  let laptop: ClipStore;
  beforeEach(() => {
    phone = device();
    laptop = device();
  });

  // @req US-061, FR-146
  it("keeps the copy on the device it was copied on", () => {
    copyAnimation(circle, phone);

    expect(clipboardName(phone)).toBe("Circle");
    expect(clipboardName(laptop)).toBeNull();
  });

  // @req US-061, FR-147
  it("pastes only the chosen settings and keeps the patterns running", () => {
    copyAnimation(circle, phone);

    const { result, skipped } = pasteSettings(phone, [pulse, chase], ["speed"]);

    expect(skipped).toEqual([]);
    expect(result.map((a) => a.cycle)).toEqual([4, 4]);
    expect(result.map((a) => a.running)).toEqual([true, false]);
    expect(result[0]).toEqual({ ...pulse, cycle: 4 });
  });

  // @req US-061, FR-147
  it("skips shape and steps for another attribute type and names the animation", () => {
    copyAnimation({ ...circle, size: 60 }, phone);

    const { result, skipped } = pasteSettings(phone, [pulse], ["pattern", "size"]);

    expect(result[0]).toMatchObject({ shape: "sine", size: 60 });
    expect(skipped).toEqual(["Pulse"]);
  });

  // @req US-061, FR-147
  it("keeps the fixtures of the target unless they are chosen", () => {
    copyAnimation(circle, phone);

    expect(pasteSettings(phone, [pulse], ["size"]).result[0]?.group).toBe("Front wash");
    expect(pasteSettings(phone, [pulse], ["group"]).result[0]?.group).toBe("Movers");
  });

  // @req US-061, FR-146
  it("offers Paste settings only when something is copied", () => {
    expect(canPaste(phone)).toBe(false);
    copyAnimation(circle, phone);
    expect(canPaste(phone)).toBe(true);
  });
});

describe("duplicate", () => {
  // @req US-062, FR-148
  it("creates a stopped copy with the same settings next to the original", () => {
    const list = duplicate([pulse, { ...chase, running: true }, circle], [3], 10);

    expect(list.map((a) => a.name)).toEqual(["Pulse", "Chase", "Chase 2", "Circle"]);
    expect(list[2]).toEqual({ ...chase, id: 10, name: "Chase 2", running: false });
  });

  // @req US-062, FR-148
  it("uses the next free number", () => {
    const list = duplicate([chase, anim(4, "Chase 2")], [3], 10);

    expect(list.map((a) => a.name)).toEqual(["Chase", "Chase 3", "Chase 2"]);
  });

  // @req US-062, FR-148
  it("duplicates several animations at once", () => {
    const list = duplicate([pulse, circle], [1, 2], 10);

    expect(list.map((a) => a.name)).toEqual(["Pulse", "Pulse 2", "Circle", "Circle 2"]);
  });
});

describe("undo", () => {
  // @req US-061, US-062, FR-149
  it("gives back the animations before a paste or duplicate within 8 seconds", () => {
    const undo = createUndo(8000);
    undo.record([pulse, chase], 1000);

    expect(undo.undo(8999)).toEqual([pulse, chase]);
  });

  // @req US-062, FR-149
  it("cannot undo after 8 seconds", () => {
    const undo = createUndo(8000);
    undo.record([pulse], 1000);

    expect(undo.undo(9001)).toBeNull();
  });
});
