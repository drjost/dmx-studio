// Double-click and double-tap on a fader set it to 100 % (FR-1630). Not the
// native dblclick: the same rule holds for mouse and finger.

/** The longest time between the two presses, in ms. */
export const DOUBLE_MS = 400;
/** How far the two presses may be apart, in CSS pixels. */
export const DOUBLE_PX = 20;
/** The longest a press may last to be a tap, in ms. */
const TAP_MS = 300;
/** How far a press may move before it is a drag and no tap: mouse and pen, touch. */
const DRAG_PX = 2;
const TOUCH_DRAG_PX = 10;

interface Press {
  x: number;
  y: number;
  time: number;
}

/**
 * Attaches the rule to a range input. A second tap sets the input to `full`
 * (else its maximum) and reports it as `input` and `change`, the path of a
 * move by hand.
 */
// @req FR-1630
export function fullOnDouble(full?: () => number) {
  return (input: HTMLInputElement) => {
    // CSS keeps a double-tap from zooming or selecting (app.css).
    input.dataset.doubleFull = "";
    let press: (Press & { pointer: number; slop: number; dragged: boolean }) | undefined;
    let tap: Press | undefined;
    let pending: ReturnType<typeof setTimeout> | undefined;
    const moved = (e: PointerEvent) => {
      if (press?.pointer !== e.pointerId) return;
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) > press.slop) press.dragged = true;
    };
    const set = () => {
      input.value = full ? String(full()) : input.max;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      // Ends the hold of the position (FR-1506), as letting go does.
      input.dispatchEvent(new Event("change", { bubbles: true }));
    };
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      // A second finger on the fader ends the gesture.
      if (press && press.pointer !== e.pointerId) return cancel();
      const slop = e.pointerType === "touch" ? TOUCH_DRAG_PX : DRAG_PX;
      const at = { x: e.clientX, y: e.clientY, time: e.timeStamp };
      press = { ...at, pointer: e.pointerId, slop, dragged: false };
    };
    const up = (e: PointerEvent) => {
      moved(e);
      if (press?.pointer !== e.pointerId) return;
      const { x, y, time, dragged } = press;
      press = undefined;
      // A drag or a long press: the count starts anew.
      const tapped = !dragged && e.timeStamp - time <= TAP_MS;
      const second =
        tapped &&
        tap !== undefined &&
        time - tap.time <= DOUBLE_MS &&
        Math.hypot(x - tap.x, y - tap.y) <= DOUBLE_PX;
      tap = tapped && !second ? { x, y, time } : undefined;
      // After the events of this release, so that they do not undo the value.
      if (second && !input.disabled) pending = setTimeout(set);
    };
    const cancel = () => {
      press = undefined;
      tap = undefined;
    };
    input.addEventListener("pointerdown", down);
    input.addEventListener("pointermove", moved);
    input.addEventListener("pointerup", up);
    input.addEventListener("pointercancel", cancel);
    return () => {
      clearTimeout(pending);
      input.removeEventListener("pointerdown", down);
      input.removeEventListener("pointermove", moved);
      input.removeEventListener("pointerup", up);
      input.removeEventListener("pointercancel", cancel);
    };
  };
}
