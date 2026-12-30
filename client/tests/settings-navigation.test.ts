// Navigating to a section of Settings in the wide layout, through the whole
// app: each navigation scrolls to the section once, live updates never do.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../src/App.svelte";
import { show } from "./fixtures/show";

class FakeSocket {
  static last: FakeSocket;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(public url: string) {
    FakeSocket.last = this;
  }
  send() {}
  close() {}
  get(message: unknown) {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
}

const MASTER_ICON = "This device is the master device";

let view: object | undefined;
/** The IDs of the elements scrolled into view since the last look. */
let scrolled: string[] = [];
let seq = 0;
let scrollDescriptor: PropertyDescriptor | undefined;
let widthDescriptor: PropertyDescriptor | undefined;

/** Lets effects and anything deferred by a tick, frame or timer run. */
async function settle() {
  flushSync();
  await vi.advanceTimersByTimeAsync(100);
  flushSync();
}

/** The scroll calls made since the last call of this function. */
function scrolls(): string[] {
  return scrolled.splice(0);
}

/** What the server sends while somebody works on the show. */
async function liveUpdates() {
  for (const grand_master of [60, 40]) {
    seq += 1;
    FakeSocket.last.get({ type: "State", run: 1, seq, state: show({ grand_master }) });
    await settle();
  }
  FakeSocket.last.get({ type: "Master", master: true, fallback_in_ms: null });
  await settle();
}

async function click(element: HTMLElement | null | undefined) {
  if (!element) throw new Error("Missing control");
  element.click();
  await settle();
}

const output = () => click(document.querySelector<HTMLElement>("header .state button.output"));
const master = () =>
  click(document.querySelector<HTMLElement>(`header button[aria-label="${MASTER_ICON}"]`));
async function menuSettings() {
  await click(document.querySelector<HTMLElement>("header button.brand"));
  await click(
    [...document.querySelectorAll<HTMLElement>('header [role="menuitem"]')].find(
      (b) => b.textContent.trim() === "Settings",
    ),
  );
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  widthDescriptor = Object.getOwnPropertyDescriptor(window, "innerWidth");
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 });
  scrollDescriptor = Object.getOwnPropertyDescriptor(Element.prototype, "scrollIntoView");
  Element.prototype.scrollIntoView = function () {
    scrolled.push(this.id);
  };
  view = mount(App, { target: document.body });
  flushSync();
  FakeSocket.last.onopen?.();
  seq = 0;
  await liveUpdates();
  scrolls();
});

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
  scrolled = [];
  if (scrollDescriptor)
    Object.defineProperty(Element.prototype, "scrollIntoView", scrollDescriptor);
  else Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  if (widthDescriptor) Object.defineProperty(window, "innerWidth", widthDescriptor);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("navigating to a section of Settings in the wide layout", () => {
  // @req FR-526
  it("scrolls to Output again when the output state is clicked a second time", async () => {
    await output();
    expect(scrolls()).toEqual(["output"]);
    await liveUpdates();
    expect(scrolls()).toEqual([]);
    await output();
    expect(scrolls()).toEqual(["output"]);
    await liveUpdates();
    expect(scrolls()).toEqual([]);
  });

  // @req FR-1416, FR-526
  it("scrolls to Master device again when the master icon is clicked a second time", async () => {
    await master();
    expect(scrolls()).toEqual(["master"]);
    await liveUpdates();
    expect(scrolls()).toEqual([]);
    await master();
    expect(scrolls()).toEqual(["master"]);
    await liveUpdates();
    expect(scrolls()).toEqual([]);
  });

  // @req FR-526, FR-1416
  it("scrolls once to each section chosen in turn and never on live updates", async () => {
    for (const [choose, id] of [
      [output, "output"],
      [master, "master"],
      [output, "output"],
    ] as const) {
      await choose();
      expect(scrolls()).toEqual([id]);
      await liveUpdates();
      expect(scrolls()).toEqual([]);
    }
  });

  // @req FR-526
  it("does not scroll for the Settings entry of the project menu", async () => {
    await menuSettings();
    expect(document.querySelector("#output")).not.toBeNull();
    expect(scrolls()).toEqual([]);
    await output();
    expect(scrolls()).toEqual(["output"]);
    await menuSettings();
    await liveUpdates();
    expect(scrolls()).toEqual([]);
  });
});
