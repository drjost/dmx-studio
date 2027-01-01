// Mounting the effects screen of a wide window and reading its tree, view bar
// and right panel by roles and accessible names (US-905 to US-907).
import { flushSync, mount, unmount } from "svelte";
import EffectsScreen from "../../src/screens/EffectsScreen.svelte";
import type { ScreenContext } from "../../src/screens/context";
import type { ClientMessage } from "../../src/protocol/ClientMessage";
import type { State } from "../../src/protocol/State";
import { messages } from "../../src/lib/messages.svelte";
import { forgetSearches } from "../../src/lib/viewbar";
import { liveProps } from "./props.svelte";
import { make, state } from "./effectscreen";
import { all, must, text } from "./dom";

let mounted: ReturnType<typeof mount> | undefined;

export async function close() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
}

export async function reset() {
  await close();
  window.localStorage.clear();
  window.sessionStorage.clear();
  forgetSearches();
  messages.reset();
}

/** Two effects of Chase and one of Flat. */
export const two = (patch: Partial<State> = {}) =>
  state(
    [
      make(),
      make({ name: "Back chase", targets: [{ type: "Group", group: "Front" }], order: [] }),
      make({ name: "Still", definition: "Flat", targets: [], order: [] }),
    ],
    patch,
  );

export function open(show: State = two(), patch: Partial<ScreenContext> = {}) {
  const sent: ClientMessage[] = [];
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show,
      send: (m: ClientMessage) => sent.push(m),
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: () => {},
      open: () => {},
      connected: true,
      section: undefined,
      ...patch,
    } as unknown as ScreenContext,
  });
  mounted = mount(EffectsScreen, { target: document.body, props });
  flushSync();
  /** What the server answers: a new project state or library. */
  const receive = (next: Partial<ScreenContext>) => {
    props.ctx = { ...props.ctx, ...next };
    flushSync();
  };
  return { sent, receive };
}

export const bar = () =>
  must(document.querySelector<HTMLElement>('[role="toolbar"][aria-label="Effects view bar"]'));
export const tree = () =>
  must(document.querySelector<HTMLElement>('nav[aria-label="Definitions and effects"]'));
export const groups = () => document.querySelector('nav[aria-label="Groups and fixtures"]');
export const stepPanel = () =>
  document.querySelector<HTMLElement>('nav[aria-label="Step library"]');

/** The accessible name of a control, as far as these views need it. */
export const nameOf = (e: Element) => e.getAttribute("aria-label") ?? text(e);

export function press(element: Element) {
  // A menu that closes on a pointer down outside it must not lose the press.
  element.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  flushSync();
  (element as HTMLElement).click();
  flushSync();
}

/** The definition of the project in the tree, which opens its editor. */
export const definitionButton = (name: string) =>
  must(
    all("button", tree()).find((b) => new RegExp(`^${name}\\s*\\d+$`).test(text(b))),
  ) as HTMLButtonElement;

export const heading = () => text(document.querySelector("h1"));

export function type(field: HTMLInputElement, value: string) {
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}
