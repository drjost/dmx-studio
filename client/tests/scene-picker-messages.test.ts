// The list of the scene picker stays clear of the message bar (US-912,
// FR-1637, FR-1613). The test DOM has no layout, so the places of the picker,
// the masters bar and the message bar are given as a browser would have them.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../src/App.svelte";
import { show } from "./fixtures/show";
import { must } from "./fixtures/dom";
import { openPicker, sceneList } from "./fixtures/picker";

class FakeSocket {
  static last: FakeSocket;
  readyState = 1;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor() {
    FakeSocket.last = this;
  }
  send() {}
  close() {}
}

/** The height of the tab bar and of the masters bar on the upright phone. */
const TABS = 60;
const MASTERS = 65;

interface Screen {
  name: string;
  width: number;
  height: number;
  /** The top of the button of the picker. */
  button: number;
  /** What lies below the message bar: nothing, or the bars of the phone. */
  below: number;
}

const SCREENS: Screen[] = [
  // Each button is where the list would reach into the message bar.
  { name: "the wide layout", width: 1440, height: 800, button: 200, below: 0 },
  { name: "the phone held sideways", width: 844, height: 390, button: 60, below: 0 },
  // The button is 8 px below the top of the masters bar.
  {
    name: "the upright phone",
    width: 390,
    height: 800,
    button: 800 - TABS - MASTERS + 8,
    below: TABS + MASTERS,
  },
];

let mounted: ReturnType<typeof mount> | undefined;
let bar = 0;
const watching = new Set<() => void>();

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  watching.clear();
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

async function settle() {
  flushSync();
  await vi.advanceTimersByTimeAsync(100);
  flushSync();
}

/** The top edge of the message bar. */
const barTop = (screen: Screen) => screen.height - screen.below - bar;

function layOut(screen: Screen) {
  const rect = (e: Element) => {
    if (e.matches('[aria-label^="Recall scene"]')) return new DOMRect(20, screen.button, 112, 34);
    if (e.matches('.messages, [aria-label="Messages"]'))
      return new DOMRect(0, barTop(screen), screen.width, bar);
    if (e.matches(".masters")) return new DOMRect(0, screen.button - 8, screen.width, MASTERS);
    return new DOMRect();
  };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return rect(this);
  });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return rect(this).height;
  });
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(150);
  // More scenes than fit anywhere.
  vi.spyOn(Element.prototype, "scrollHeight", "get").mockReturnValue(1000);
}

async function app(screen: Screen, height: number) {
  bar = height;
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  // As a browser does: the observer is told which elements have their size.
  vi.stubGlobal(
    "ResizeObserver",
    class {
      targets = new Set<Element>();
      constructor(private callback: ResizeObserverCallback) {}
      read = (elements: Element[] = [...this.targets]) => {
        const entries = elements.map((target) => {
          const contentRect = target.getBoundingClientRect();
          const size = [{ inlineSize: contentRect.width, blockSize: contentRect.height }];
          return { target, contentRect, borderBoxSize: size, contentBoxSize: size };
        });
        if (entries.length) this.callback(entries as unknown as ResizeObserverEntry[], this);
      };
      observe(target: Element) {
        this.targets.add(target);
        watching.add(this.read);
        this.read([target]);
      }
      unobserve(target: Element) {
        this.targets.delete(target);
      }
      disconnect() {
        this.targets.clear();
        watching.delete(this.read);
      }
    },
  );
  vi.stubGlobal("innerWidth", screen.width);
  vi.stubGlobal("innerHeight", screen.height);
  layOut(screen);
  mounted = mount(App, { target: document.body });
  flushSync();
  window.dispatchEvent(new Event("resize"));
  FakeSocket.last.onopen?.();
  const state = show({
    fixtures: [],
    scenes: Array.from({ length: 30 }, (_, i) => ({
      name: `Scene ${i + 1}`,
      fade_ms: 2000,
      values: [],
    })),
    current_scene: "Scene 1",
  });
  FakeSocket.last.onmessage?.({ data: JSON.stringify({ type: "State", run: 1, seq: 1, state }) });
  await settle();
  const shell = must(document.querySelector<HTMLElement>(".shell"));
  expect(shell.style.getPropertyValue("--msg-h"), "the app knows the bar").toBe(`${height}px`);
}

/** Where the list is, from its styles in the window. */
function edges(screen: Screen) {
  const style = must(sceneList() as HTMLElement | null).style;
  const px = (value: string) => {
    const found = /^(-?[\d.]+)px$/.exec(value);
    return found ? Number(found[1]) : undefined;
  };
  const height = must(px(style.maxHeight));
  const top = px(style.top);
  if (top !== undefined) return { top, bottom: top + Math.min(height, 1000), height };
  const bottom = screen.height - must(px(style.bottom));
  return { top: bottom - Math.min(height, 1000), bottom, height };
}

function assertClear(screen: Screen) {
  const list = edges(screen);
  expect(list.bottom, "the list ends above the message bar").toBeLessThanOrEqual(barTop(screen));
  expect(list.top, "the list starts within the window").toBeGreaterThanOrEqual(0);
  expect(list.height, "the list can be used").toBeGreaterThanOrEqual(88);
}

describe.each(SCREENS)("the list of the scene picker in $name", (screen) => {
  // @req US-912, FR-1637, FR-1613
  it("opens clear of the message bar", async () => {
    await app(screen, 60);

    openPicker();
    await settle();

    assertClear(screen);
  });

  // @req US-912, FR-1637, FR-1613
  it("stays clear of the message bar when the bar grows while it is open", async () => {
    await app(screen, 28);
    openPicker();
    await settle();

    bar = 90;
    watching.forEach((read) => read());
    await settle();
    await settle();

    expect(sceneList(), "still open").not.toBeNull();
    assertClear(screen);
  });
});
