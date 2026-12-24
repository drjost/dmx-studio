// Touch instead of dragging and the right mouse button (US-109, ADR-0063).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";

/** How long a finger is held before a long press. */
// @req FR-512, FR-515
export const LONG_PRESS_MS = 500;

/** How far the finger may move, in CSS pixels, before the press counts as scrolling. */
const SLOP = 10;

export interface LongPress {
  down(x: number, y: number): void;
  move(x: number, y: number): void;
  /** Ends the press; true if the long press fired, so the tap must be ignored. */
  up(): boolean;
  cancel(): void;
}

/** Calls `fire` when a finger is held still for 0.5 seconds. */
// @req FR-512, FR-515
export function longPress(fire: () => void): LongPress {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let start = { x: 0, y: 0 };
  let fired = false;
  const clear = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  return {
    down(x, y) {
      clear();
      fired = false;
      start = { x, y };
      timer = setTimeout(() => {
        timer = undefined;
        fired = true;
        fire();
      }, LONG_PRESS_MS);
    },
    move(x, y) {
      if (Math.hypot(x - start.x, y - start.y) > SLOP) clear();
    },
    up() {
      clear();
      const was = fired;
      fired = false;
      return was;
    },
    cancel() {
      clear();
      fired = false;
    },
  };
}

/** What a long press does: move an item that can be dragged, else open its menu. */
// @req FR-512, FR-515
export function longPressAction(movable: boolean): "move" | "menu" {
  return movable ? "move" : "menu";
}

/** The items a long press moves: the selection if the held item is selected, else the item. */
// @req FR-512
export function movedItems(id: number, selection: number[]): number[] {
  return selection.includes(id) ? [...selection] : [id];
}

/**
 * The messages that put the moved fixtures into group `to` and out of the
 * group `from` under whose header they were picked up (Q-276).
 */
// @req FR-513
export function groupMoveMessages(
  show: State,
  moved: number[],
  from: string | null,
  to: string,
): ClientMessage[] {
  const target = show.groups.find((g) => g.name === to);
  if (!target || from === to) return [];
  const messages: ClientMessage[] = [];
  const source = show.groups.find((g) => g.name === from);
  if (source) {
    messages.push({
      type: "SetGroupFixtures",
      name: source.name,
      fixtures: source.fixtures.filter((id) => !moved.includes(id)),
    });
  }
  const added = moved.filter((id) => !target.fixtures.includes(id));
  messages.push({ type: "SetGroupFixtures", name: to, fixtures: [...target.fixtures, ...added] });
  return messages;
}

/** Svelte attachment: a long press by touch on the node calls `fire`. */
// @req FR-512, FR-515
export function onLongPress(fire: () => void): (node: HTMLElement) => () => void {
  return (node) => {
    const press = longPress(fire);
    let touching = false;
    let suppress = false;
    const down = (e: PointerEvent) => {
      touching = e.pointerType === "touch";
      if (touching) press.down(e.clientX, e.clientY);
    };
    const move = (e: PointerEvent) => press.move(e.clientX, e.clientY);
    const end = () => {
      if (press.up()) suppress = true;
    };
    const cancel = () => press.cancel();
    // A fired long press must not also act as a tap.
    const click = (e: MouseEvent) => {
      if (suppress) {
        suppress = false;
        e.preventDefault();
        e.stopPropagation();
      }
    };
    // The browser's own long-press menu would hide ours.
    const menu = (e: Event) => {
      if (touching) e.preventDefault();
    };
    const events: [string, EventListener, boolean][] = [
      ["pointerdown", down as EventListener, false],
      ["pointermove", move as EventListener, false],
      ["pointerup", end, false],
      ["pointercancel", cancel, false],
      ["pointerleave", cancel, false],
      ["click", click as EventListener, true],
      ["contextmenu", menu, false],
    ];
    for (const [type, listener, capture] of events) node.addEventListener(type, listener, capture);
    return () => {
      press.cancel();
      for (const [type, listener, capture] of events) {
        node.removeEventListener(type, listener, capture);
      }
    };
  };
}
