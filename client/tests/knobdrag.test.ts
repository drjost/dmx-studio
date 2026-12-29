// A knob turned by dragging up and down, without a fader (US-707).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import LiveControl from "../src/components/LiveControl.svelte";
import cardSource from "../src/components/LiveCard.svelte?raw";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { State } from "../src/protocol/State";
import { all, must, text } from "./fixtures/dom";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

function knob(patch: Partial<Control> = {}, at = 20, state: Partial<State> = {}) {
  const control = {
    kind: "Knob",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    name: "Speed",
    label: "Speed",
    behaviour: "Size",
    targets: [{ type: "Effect", name: "Strobe" }],
    ...patch,
  } as Control;
  const sent: ClientMessage[] = [];
  mounted = mount(LiveControl, {
    target: document.body,
    props: {
      control,
      show: show({ control_levels: [{ control: control.name, level: at }], ...state }),
      selection: [],
      send: (m: ClientMessage) => sent.push(m),
    },
  });
  flushSync();
  const dial = must(document.querySelector<HTMLElement>('.live.Knob .frame[role="slider"]'));
  // jsdom knows no active pointer for an event made by a test.
  dial.setPointerCapture = () => {};
  return { dial, sent };
}

const value = (dial: Element) => Number(dial.getAttribute("aria-valuenow"));
const levels = (sent: ClientMessage[]) =>
  sent.flatMap((m) => (m.type === "SetControlLevel" ? [m.level] : []));

function mouse(target: Element, type: string, y: number, more: MouseEventInit = {}) {
  const event = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    button: 0,
    clientX: 100,
    clientY: y,
    ...more,
  });
  target.dispatchEvent(event);
  flushSync();
  return event;
}

function keyDown(target: Element, key: string) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  target.dispatchEvent(event);
  flushSync();
  return event;
}

describe("a knob card", () => {
  // @req US-707, FR-1287
  it("shows the dial with its name and value and no fader", () => {
    const { dial } = knob();
    expect(all("input")).toEqual([]);
    expect(document.querySelector(".live.Knob .dial svg")).not.toBeNull();
    expect(text(document.querySelector(".live.Knob .cardtitle"))).toContain("Speed");
    expect(text(document.querySelector(".live.Knob .val"))).toContain("20");
    expect(dial.getAttribute("aria-label")).toBe("Speed");
    expect(dial.getAttribute("aria-valuemin")).toBe("0");
    expect(dial.getAttribute("aria-valuemax")).toBe("100");
    expect(value(dial)).toBe(20);
  });
});

describe("a drag on a knob", () => {
  // @req US-707, FR-1287, FR-1288
  it("starts on the card title and continues over its value", () => {
    const { dial, sent } = knob();
    mouse(must(dial.querySelector(".cardtitle")), "pointerdown", 300);
    mouse(must(dial.querySelector(".val")), "pointermove", 200);
    expect(value(dial)).toBe(70);
    expect(levels(sent)).toEqual([70]);
  });

  // @req US-707, FR-1288
  it("changes the value by the full travel over 200 px, up raises", () => {
    const { dial, sent } = knob();
    mouse(dial, "pointerdown", 300);
    mouse(dial, "pointermove", 200);
    expect(value(dial)).toBe(70);
    mouse(dial, "pointermove", 280);
    expect(value(dial)).toBe(30);
    mouse(dial, "pointerup", 280);
    expect(levels(sent)).toEqual([70, 30]);
  });

  // @req US-707, FR-1288
  it("covers the travel of a Speed knob in the same way", () => {
    const { dial } = knob(
      { behaviour: "Speed", targets: [{ type: "Effect", name: "Strobe" }] },
      100,
    );
    expect(dial.getAttribute("aria-valuemax")).toBe("200");
    mouse(dial, "pointerdown", 300);
    mouse(dial, "pointermove", 250);
    expect(value(dial)).toBe(150);
  });

  // @req US-707, FR-1288
  it("stops at the ends and turns back at once", () => {
    const { dial } = knob();
    mouse(dial, "pointerdown", 600);
    mouse(dial, "pointermove", 100);
    expect(value(dial)).toBe(100);
    mouse(dial, "pointermove", 120);
    expect(value(dial)).toBe(90);
    mouse(dial, "pointermove", 700);
    expect(value(dial)).toBe(0);
  });

  // @req US-707, FR-1288
  it("ignores sideways movement and a press without movement", () => {
    const { dial, sent } = knob();
    mouse(dial, "pointerdown", 300);
    mouse(dial, "pointermove", 300, { clientX: 400 });
    mouse(dial, "pointerup", 300);
    expect(value(dial)).toBe(20);
    expect(sent).toEqual([]);
  });

  // @req US-707, FR-1288
  it("changes by a tenth with Shift held", () => {
    const { dial } = knob();
    mouse(dial, "pointerdown", 300);
    mouse(dial, "pointermove", 200, { shiftKey: true });
    expect(value(dial)).toBe(25);
  });

  // @req US-707, FR-1288
  it("does not move on a pointer that is not pressed", () => {
    const { dial, sent } = knob();
    mouse(dial, "pointermove", 100);
    mouse(dial, "pointerdown", 300);
    mouse(dial, "pointerup", 300);
    mouse(dial, "pointermove", 100);
    mouse(dial, "pointerdown", 300, { button: 2 });
    mouse(dial, "pointermove", 100);
    expect(sent).toEqual([]);
  });

  // @req US-707, FR-1289
  it("holds the pointer until it is released and keeps the page still", () => {
    const captured: number[] = [];
    const { dial } = knob();
    dial.setPointerCapture = () => void captured.push(1);
    const down = mouse(dial, "pointerdown", 300);
    expect(captured).toHaveLength(1);
    expect(down.defaultPrevented).toBe(true);
    expect(/\.live\.Knob \.frame \{[^}]*touch-action: none;/.test(cardSource)).toBe(true);
    mouse(dial, "pointerleave", 200);
    mouse(dial, "pointermove", 200);
    expect(value(dial)).toBe(70);
    mouse(dial, "pointercancel", 200);
    mouse(dial, "pointermove", 100);
    expect(value(dial)).toBe(70);
  });

  // @req US-707, FR-1288
  it("does nothing on a knob that is not linked", () => {
    const { dial, sent } = knob({ targets: [] });
    expect(dial.getAttribute("aria-disabled")).toBe("true");
    expect(dial.tabIndex).toBe(-1);
    mouse(dial, "pointerdown", 300);
    mouse(dial, "pointermove", 100);
    keyDown(dial, "End");
    expect(sent).toEqual([]);
  });
});

describe("the keyboard on a knob", () => {
  // @req US-707, FR-1290
  it("steps by 1 and 10 percent of the travel and goes to the ends", () => {
    const { dial, sent } = knob({}, 50);
    expect(dial.tabIndex).toBe(0);
    const after = (key: string) => {
      expect(keyDown(dial, key).defaultPrevented).toBe(true);
      return value(dial);
    };
    expect(after("ArrowUp")).toBe(51);
    expect(after("ArrowRight")).toBe(52);
    expect(after("ArrowDown")).toBe(51);
    expect(after("ArrowLeft")).toBe(50);
    expect(after("PageUp")).toBe(60);
    expect(after("PageDown")).toBe(50);
    expect(after("End")).toBe(100);
    expect(after("Home")).toBe(0);
    expect(levels(sent).at(-1)).toBe(0);
    expect(keyDown(dial, "a").defaultPrevented).toBe(false);
  });

  // @req US-707, FR-1290
  it("steps a Speed knob by percent of its travel", () => {
    const { dial } = knob(
      { behaviour: "Speed", targets: [{ type: "Effect", name: "Strobe" }] },
      100,
    );
    keyDown(dial, "ArrowUp");
    expect(value(dial)).toBe(102);
    keyDown(dial, "PageUp");
    expect(value(dial)).toBe(122);
  });
});
