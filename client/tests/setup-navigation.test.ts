// The link from a Fixture plan display on Live to the Stage plan sub-view of
// Setup, through the whole app: the navigation opens the sub-view once; after
// that only the operator changes it, never an update from the server.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../src/App.svelte";
import { show } from "./fixtures/show";

/** A show whose Live page holds a plan display of a group not yet on the stage plan. */
const planShow = (grand_master = 100) =>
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
                name: "Plan",
                kind: "FixturePlan",
                x: 1,
                y: 1,
                w: 3,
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

/** Lets effects and anything deferred by a tick, frame or timer run. */
async function settle() {
  flushSync();
  await vi.advanceTimersByTimeAsync(100);
  flushSync();
}

/** What the server sends while somebody works on the show. */
async function liveUpdates() {
  for (const grand_master of [60, 40]) {
    seq += 1;
    FakeSocket.last.get({ type: "State", run: 1, seq, state: planShow(grand_master) });
    await settle();
  }
  FakeSocket.last.get({ type: "Master", master: true, fallback_in_ms: null });
  await settle();
}

async function click(element: Element | null | undefined) {
  if (!(element instanceof HTMLElement)) throw new Error("Missing control");
  element.click();
  await settle();
}

const named = (selector: string, name: string) =>
  [...document.querySelectorAll(selector)].find((e) => e.textContent.trim() === name);

/** Opens a screen from the top bar. */
const screen = (name: "Live" | "Setup") => click(named('nav[aria-label="Screens"] button', name));
/** The link of the plan display on Live. */
const planLink = () => click(named("main button", "Stage plan"));
/** Picks a sub-view in the segmented control of Setup's view bar. */
const choose = (name: string) => click(named('[role="tab"]', name));
async function resize(width: number) {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
  window.dispatchEvent(new Event("resize"));
  await settle();
}
/** The sub-view of Setup that is marked as chosen. */
function chosen(): string | undefined {
  return [...document.querySelectorAll('[role="tab"][aria-selected="true"]')]
    .map((e) => e.textContent.trim())
    .find((t) => ["Fixtures", "Addresses", "Stage plan"].includes(t));
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  localStorage.clear();
  widthDescriptor = Object.getOwnPropertyDescriptor(window, "innerWidth");
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 });
  view = mount(App, { target: document.body });
  flushSync();
  FakeSocket.last.onopen?.();
  seq = 0;
  await liveUpdates();
});

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
  localStorage.clear();
  if (widthDescriptor) Object.defineProperty(window, "innerWidth", widthDescriptor);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("Setup opened from a plan display on Live", () => {
  // @req FR-911, FR-527
  it("opens the Stage plan and keeps it through live updates", async () => {
    await planLink();
    expect(chosen()).toBe("Stage plan");
    await liveUpdates();
    expect(chosen()).toBe("Stage plan");
  });

  // @req FR-1082, FR-911
  it.each(["Addresses", "Fixtures"])(
    "keeps the sub-view %s chosen afterwards when a live update arrives",
    async (name) => {
      await planLink();
      await choose(name);
      expect(chosen()).toBe(name);
      await liveUpdates();
      expect(chosen()).toBe(name);
    },
  );

  // @req FR-1082, FR-911
  it("keeps the chosen sub-view when the operator selects a fixture in it", async () => {
    await planLink();
    await choose("Addresses");
    await click(document.querySelector("main button.pick"));
    expect(chosen()).toBe("Addresses");
  });

  // @req FR-911, FR-1082
  it("opens the Stage plan again from the display after another sub-view was chosen", async () => {
    await planLink();
    await choose("Addresses");
    await screen("Live");
    await planLink();
    expect(chosen()).toBe("Stage plan");
    await liveUpdates();
    expect(chosen()).toBe("Stage plan");
  });

  // @req FR-1082
  it("shows the sub-view picked last when Setup is opened from the top bar", async () => {
    await planLink();
    await choose("Addresses");
    await screen("Live");
    await screen("Setup");
    expect(chosen()).toBe("Addresses");
    await liveUpdates();
    expect(chosen()).toBe("Addresses");
  });
});

describe("Setup opened from the top bar", () => {
  // @req FR-1082
  it("never changes the chosen sub-view on live updates", async () => {
    await screen("Setup");
    for (const name of ["Addresses", "Stage plan", "Fixtures"]) {
      await choose(name);
      await liveUpdates();
      expect(chosen()).toBe(name);
    }
  });
});

describe("Setup across a narrow-window remount", () => {
  // @req FR-1082, FR-911
  it("keeps Addresses after a plan link when the window narrows and widens", async () => {
    await planLink();
    await choose("Addresses");
    expect(chosen()).toBe("Addresses");
    await resize(390);
    await resize(1440);
    expect(chosen()).toBe("Addresses");
  });

  // @req FR-1082, FR-911
  it("keeps Stage plan after a plan link when the window remounts before a choice", async () => {
    await planLink();
    expect(chosen()).toBe("Stage plan");
    await resize(390);
    await resize(1440);
    expect(chosen()).toBe("Stage plan");
  });
});

/** The text of the plan display, to see that it is there when its link is not. */
const HINT = "Place these fixtures on the stage plan in Setup";
/** The link of a plan display anywhere in the page area. */
const link = (within = "main") => named(`${within} button.flow`, "Stage plan");
const shown = (within = "main") => document.querySelector(within)?.textContent ?? "";

/** On the phone: opens Live, drawn wide, from More › Page editor. */
async function pageEditor() {
  await click(
    [...document.querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === "Menu"),
  );
  await click(
    [...document.querySelectorAll('section[aria-label="More"] button')].find((b) =>
      b.textContent.includes("Page editor"),
    ),
  );
  expect(document.querySelector("main.forced")).not.toBeNull();
}

describe("Fixture plan link at each screen width", () => {
  // @req FR-911, FR-500
  it.each([390, 600, 800, 1023])("shows no Stage plan link at %i px, a phone layout", async (w) => {
    await resize(w);
    expect(shown()).toContain(HINT);
    expect(link()).toBeUndefined();
  });

  // @req FR-911, FR-500
  it.each([1024, 1440])("links to the Stage plan at %i px, the wide layout", async (w) => {
    await resize(w);
    expect(shown()).toContain(HINT);
    await click(link());
    expect(chosen()).toBe("Stage plan");
  });

  // @req FR-911, FR-500
  it("removes the link when the window narrows and shows it again when it widens", async () => {
    expect(link()).toBeTruthy();
    await resize(800);
    expect(shown()).toContain(HINT);
    expect(link()).toBeUndefined();
    await resize(1440);
    expect(link()).toBeTruthy();
  });

  // @req FR-911, FR-500
  it("shows no Stage plan link in the Page editor on a phone, though drawn wide", async () => {
    await resize(390);
    await pageEditor();
    expect(shown()).toContain(HINT);
    expect(link()).toBeUndefined();
  });

  // @req FR-911, FR-500
  it("shows no Stage plan link in the preview of the display's properties on a phone", async () => {
    await resize(390);
    await pageEditor();
    // Edit mode starts by holding the button (FR-545); then select the display.
    named("main button", "Edit page")?.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    await vi.advanceTimersByTimeAsync(700);
    await settle();
    await click(document.querySelector("main .control button.pick"));
    expect(shown(".field .preview")).toContain(HINT);
    expect(link(".field .preview")).toBeUndefined();
  });
});
