// Operating the scene picker of the SCENE block (FR-1128, FR-1637).
import { flushSync } from "svelte";
import { all, must, text } from "./dom";

/** The button that shows the current scene and opens the list. */
export const picker = () =>
  must(
    all("button").find((b) => b.getAttribute("aria-label")?.startsWith("Recall scene")),
  ) as HTMLButtonElement;

/** The open list, or null while the picker is closed. */
export const sceneList = () => document.querySelector('[role="listbox"]:not([hidden])');

export const options = () => all('[role="option"]', must(sceneList())) as HTMLElement[];

export function openPicker() {
  picker().focus();
  picker().click();
  flushSync();
}

export function choose(name: string) {
  openPicker();
  must(options().find((o) => text(o) === name)).click();
  flushSync();
}

/** The names of the options marked as selected. */
export const marked = () =>
  options()
    .filter((o) => o.getAttribute("aria-selected") === "true")
    .map((o) => text(o));

/** Presses a key where the focus is. */
export function press(key: string) {
  const target = must(document.activeElement);
  target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  flushSync();
}
