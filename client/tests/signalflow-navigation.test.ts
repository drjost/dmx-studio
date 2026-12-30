import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../src/App.svelte";
import { show } from "./fixtures/show";

const liveShow = (grand_master = 100) =>
  show({
    grand_master,
    layouts: [
      {
        name: "Desk",
        columns: 8,
        rows: 6,
        pages: [
          {
            name: "Show",
            controls: [
              {
                name: "Spots display",
                kind: "FixtureColours",
                x: 1,
                y: 1,
                w: 4,
                h: 2,
                display: { group: "Spots" },
              },
            ],
          },
        ],
      },
    ],
  });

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

let view: object | undefined;
let seq = 0;
let widthDescriptor: PropertyDescriptor | undefined;
let scrollDescriptor: PropertyDescriptor | undefined;
let scrolled: string[] = [];

async function settle() {
  flushSync();
  await vi.advanceTimersByTimeAsync(100);
  flushSync();
}

async function state(grand_master: number) {
  FakeSocket.last.get({ type: "State", run: 1, seq: ++seq, state: liveShow(grand_master) });
  await settle();
}

async function click(element: Element | null | undefined) {
  if (!(element instanceof HTMLElement)) throw new Error("Missing control");
  element.click();
  await settle();
}

async function openFixture() {
  await click(document.querySelector('main button[aria-label="Spot 1, show values"]'));
  FakeSocket.last.get({
    type: "Values",
    report: {
      fixtures: [{ fixture: 3, before: [255, 0, 0, 0, 0], output: [255, 0, 0, 0, 0], sources: [] }],
      channels: [],
      group_channels: [],
      outputs: [],
    },
  });
  await settle();
  await click(
    [...document.querySelectorAll("main button")].find(
      (b) => b.textContent.trim() === "Open in Signal flow",
    ),
  );
  expect(document.querySelector('article[aria-label="Spot 1"]')).not.toBeNull();
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  widthDescriptor = Object.getOwnPropertyDescriptor(window, "innerWidth");
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 });
  scrollDescriptor = Object.getOwnPropertyDescriptor(Element.prototype, "scrollIntoView");
  Element.prototype.scrollIntoView = function () {
    scrolled.push(this.getAttribute("aria-label") ?? "");
  };
  view = mount(App, { target: document.body });
  flushSync();
  FakeSocket.last.onopen?.();
  seq = 0;
  await state(100);
  scrolled = [];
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

describe("Signal flow opened for a fixture from Live", () => {
  // @req FR-1032, FR-910
  it("scrolls to that fixture once, then leaves scroll alone through State messages", async () => {
    await openFixture();
    expect(scrolled.splice(0)).toEqual(["Spot 1"]);
    for (const grand_master of [80, 60, 40]) {
      await state(grand_master);
      expect(scrolled.splice(0)).toEqual([]);
    }
  });

  // @req FR-1032, FR-910
  it("scrolls again when the fixture is opened anew", async () => {
    await openFixture();
    expect(scrolled.splice(0)).toEqual(["Spot 1"]);
    await click(
      [...document.querySelectorAll('nav[aria-label="Screens"] button')].find(
        (b) => b.textContent.trim() === "Live",
      ),
    );
    await openFixture();
    expect(scrolled.splice(0)).toEqual(["Spot 1"]);
  });
});
