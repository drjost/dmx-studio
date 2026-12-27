import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { State } from "../src/protocol/State";
import {
  LONG_PRESS_MS,
  groupMoveMessages,
  longPress,
  longPressAction,
  movedItems,
  onLongPress,
} from "../src/lib/touch";

function show(): State {
  return {
    fixture_types: [],
    fixtures: [],
    universes: [],
    scenes: [],
    groups: [
      { name: "Front", fixtures: [1, 2, 3] },
      { name: "Back", fixtures: [4] },
    ],
    palettes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    located: [],
    layouts: [],
    grand_master: 100,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
  };
}

describe("long press", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  // @req US-109, FR-512, FR-515
  it("fires after holding a finger for 0.5 seconds", () => {
    const fired = vi.fn();
    const press = longPress(fired);

    press.down(10, 10);
    vi.advanceTimersByTime(LONG_PRESS_MS - 1);
    expect(fired).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);

    expect(LONG_PRESS_MS).toBe(500);
    expect(fired).toHaveBeenCalledTimes(1);
    expect(press.up()).toBe(true);
  });

  // @req US-109, FR-512
  it("is a normal tap when the finger is lifted earlier", () => {
    const fired = vi.fn();
    const press = longPress(fired);

    press.down(10, 10);
    vi.advanceTimersByTime(300);
    expect(press.up()).toBe(false);
    vi.advanceTimersByTime(500);

    expect(fired).not.toHaveBeenCalled();
  });

  // @req US-109, FR-512
  it("does not fire when the finger moves away, for example to scroll", () => {
    const fired = vi.fn();
    const press = longPress(fired);

    press.down(10, 10);
    press.move(10, 40);
    vi.advanceTimersByTime(600);

    expect(fired).not.toHaveBeenCalled();
  });

  // @req US-109, FR-512, FR-515
  it("moves an item that can be moved and opens the menu of one that cannot", () => {
    expect(longPressAction(true)).toBe("move");
    expect(longPressAction(false)).toBe("menu");
  });
});

describe("long press on an element", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  function pointer(type: string, pointerType: string, x = 5, y = 5): Event {
    return Object.assign(new Event(type, { bubbles: true, cancelable: true }), {
      pointerType,
      clientX: x,
      clientY: y,
    });
  }

  // @req US-109, FR-512, FR-515
  it("fires for a finger held on the element and swallows the tap that follows", () => {
    const node = document.createElement("div");
    const fired = vi.fn();
    const tapped = vi.fn();
    node.addEventListener("click", tapped);
    const detach = onLongPress(fired)(node);

    node.dispatchEvent(pointer("pointerdown", "touch"));
    vi.advanceTimersByTime(LONG_PRESS_MS);
    node.dispatchEvent(pointer("pointerup", "touch"));
    node.dispatchEvent(new Event("click", { bubbles: true, cancelable: true }));
    const menu = new Event("contextmenu", { cancelable: true });
    node.dispatchEvent(menu);

    expect(fired).toHaveBeenCalledTimes(1);
    expect(tapped).not.toHaveBeenCalled();
    expect(menu.defaultPrevented).toBe(true);
    detach();
  });

  // @req US-109, FR-512
  it("ignores the mouse, moved fingers and detached elements", () => {
    const node = document.createElement("div");
    const fired = vi.fn();
    const detach = onLongPress(fired)(node);

    node.dispatchEvent(pointer("pointerdown", "mouse"));
    vi.advanceTimersByTime(LONG_PRESS_MS);
    node.dispatchEvent(pointer("pointerdown", "touch", 0, 0));
    node.dispatchEvent(pointer("pointermove", "touch", 0, 50));
    vi.advanceTimersByTime(LONG_PRESS_MS);
    node.dispatchEvent(pointer("pointerdown", "touch"));
    node.dispatchEvent(pointer("pointercancel", "touch"));
    vi.advanceTimersByTime(LONG_PRESS_MS);
    detach();
    node.dispatchEvent(pointer("pointerdown", "touch"));
    vi.advanceTimersByTime(LONG_PRESS_MS);

    expect(fired).not.toHaveBeenCalled();
  });
});

describe("moving fixtures to a group by touch", () => {
  // @req US-109, FR-512
  it("moves the held fixture, and the whole selection if it is selected", () => {
    expect(movedItems(2, [1, 3])).toEqual([2]);
    expect(movedItems(3, [1, 3])).toEqual([1, 3]);
  });

  // @req US-109, FR-513
  it("puts the moved fixtures into the tapped group and out of the group they came from", () => {
    expect(groupMoveMessages(show(), [1, 2], "Front", "Back")).toEqual([
      { type: "SetGroupFixtures", name: "Front", fixtures: [3] },
      { type: "SetGroupFixtures", name: "Back", fixtures: [4, 1, 2] },
    ]);
  });

  // @req US-109, FR-513
  it("only adds fixtures that came from no group", () => {
    expect(groupMoveMessages(show(), [5], null, "Back")).toEqual([
      { type: "SetGroupFixtures", name: "Back", fixtures: [4, 5] },
    ]);
  });

  // @req US-109, FR-513
  it("changes nothing when dropped on the group they came from or on a missing group", () => {
    expect(groupMoveMessages(show(), [1], "Front", "Front")).toEqual([]);
    expect(groupMoveMessages(show(), [1], "Front", "Gone")).toEqual([]);
  });
});
