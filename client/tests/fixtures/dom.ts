// Reading and operating a mounted component in a test.
import { flushSync } from "svelte";

export const all = (selector: string, within: ParentNode = document) => [
  ...within.querySelectorAll(selector),
];

export const text = (e: Element | undefined | null) =>
  (e?.textContent ?? "").replace(/\s+/g, " ").trim();

/** The button or menu item with this accessible name (label or text). */
export function button(name: string, within: ParentNode = document): HTMLButtonElement {
  const found = all("button", within).find(
    (b) => (b.getAttribute("aria-label") ?? text(b)) === name,
  );
  if (!found) throw new Error(`no button ${name}`);
  return found as HTMLButtonElement;
}

export function click(name: string, within: ParentNode = document) {
  button(name, within).click();
  flushSync();
}

export function key(target: Element, name: string) {
  target.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true }));
  flushSync();
}

/** The value, where the test expects one to be there. */
export function must<T>(value: T | null | undefined): T {
  if (value === null || value === undefined) throw new Error("nothing there");
  return value;
}
