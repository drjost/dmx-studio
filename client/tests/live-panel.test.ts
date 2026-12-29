// The one right panel of Live: Scenes, Palettes, Position and the properties
// of the edit mode (US-702).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import LiveScreen from "../src/screens/LiveScreen.svelte";
import liveSource from "../src/screens/LiveScreen.svelte?raw";
import setupSource from "../src/screens/setup/PropertyPanel.svelte?raw";
import pagesSource from "../src/ControlPages.svelte?raw";
import linkSource from "../src/components/ControlProperties.svelte?raw";
import type { ScreenContext } from "../src/screens/context";
import type { Layout } from "../src/protocol/Layout";
import { all, button, click, must, text } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => window.localStorage.clear());
afterEach(async () => {
  await leave();
  vi.useRealTimers();
});
async function leave() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
}

const desk: Layout = {
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [
    {
      name: "Show",
      controls: [{ kind: "Button", x: 1, y: 1, w: 1, h: 1, name: "Go", targets: [] }],
    },
  ],
};

function open(patch: Partial<ScreenContext> = {}) {
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show: show({ layouts: [desk] }),
      send: () => {},
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [3],
      select: () => {},
      open: () => {},
      connected: true,
      section: undefined,
      ...patch,
    } as unknown as ScreenContext,
  });
  mounted = mount(LiveScreen, { target: document.body, props });
  flushSync();
}

const bar = () => must(document.querySelector(".viewbar"));
const panels = () => all(".dock, .sheet, aside.side");
const panel = () => must(document.querySelector('[role="dialog"]'));
const heading = (p: Element) => text(p.querySelector("h2"));
const toggle = (name: string) =>
  must(
    all('[data-zone="right"] button', bar()).find((b) => text(b).startsWith(name)),
  ) as HTMLButtonElement;
const press = (name: string) => {
  toggle(name).click();
  flushSync();
};
const pressed = () =>
  all('[data-zone="right"] button[aria-pressed="true"]', bar()).map((b) => text(b).split(" ")[0]);

const NAMES = ["Scenes", "Palettes", "Position"];

describe("the right panel of Live from 1280 px", () => {
  // @req US-702, FR-1267
  it.each(NAMES)("docks %s with the head of the panel of Setup", (name) => {
    open();
    press(name);
    const p = panel();
    expect(p.classList.contains("dock")).toBe(true);
    expect(p.getAttribute("aria-modal")).toBe("false");
    const head = must(p.querySelector(".dock-head"));
    expect(heading(head)).toBe(name);
    expect(text(head.querySelector(".sub"))).not.toBe("");
    expect(button(`Close ${name}`, head)).toBeTruthy();
    // One head only: the content brings no title of its own.
    expect(all("h2", p)).toHaveLength(1);
    expect(panels()).toEqual([p]);
  });

  // @req US-702, FR-1267
  it("is as wide as the Properties panel of Setup", () => {
    const width = (source: string, rule: string) =>
      new RegExp(`\\n  \\${rule} \\{[^}]*?\\bwidth: (\\d+px)`).exec(source)?.[1];
    const setup = width(setupSource, ".props");
    expect(setup).toBeDefined();
    expect(width(liveSource, ".live-panel")).toBe(setup);
    expect(width(pagesSource, ".side")).toBe(setup);
    expect(width(linkSource, ".side")).toBe(setup);
  });

  // @req US-702, FR-1267
  it("shows the modes of Palettes below the head", () => {
    open();
    press("Palettes");
    const p = panel();
    const modes = must(p.querySelector('[role="group"][aria-label="Mode"]'));
    expect(must(p.querySelector(".dock-head")).contains(modes)).toBe(false);
    expect(all("button", modes).map(text)).toEqual(["Use", "Edit"]);
  });

  // @req US-702, FR-1268
  it("replaces the open panel and closes it by its toggle or by Close", () => {
    open();
    press("Scenes");
    press("Palettes");
    expect(heading(panel())).toBe("Palettes");
    expect(pressed()).toEqual(["Palettes"]);
    press("Palettes");
    expect(panels()).toEqual([]);
    for (const name of NAMES) {
      press(name);
      click(`Close ${name}`);
      expect(panels()).toEqual([]);
      expect(pressed()).toEqual([]);
    }
  });

  // @req US-702, FR-1268
  it("is open again when Live opens again on the device", async () => {
    open();
    press("Position");
    await leave();
    open();
    expect(heading(panel())).toBe("Position");
  });

  // @req US-702, FR-1267
  it("is a drawer with title and Close below 1280 px", () => {
    open({ width: 1024, panels: "drawer" });
    for (const name of NAMES) {
      press(name);
      const p = panel();
      expect(p.classList.contains("drawer")).toBe(true);
      expect(p.getAttribute("aria-modal")).toBe("true");
      expect(all("h2", p).map(text)).toEqual([name]);
      click("Close", p);
      expect(panels()).toEqual([]);
    }
  });
});

describe("the right panel of Live in edit mode", () => {
  function edit() {
    vi.useFakeTimers();
    open();
    button("Hold to edit this page", bar()).dispatchEvent(new Event("pointerdown"));
    vi.advanceTimersByTime(700);
    flushSync();
  }
  const properties = () => document.querySelector("aside.side")?.getAttribute("aria-label");
  const select = () => {
    (must(document.querySelector("button.pick")) as HTMLButtonElement).click();
    flushSync();
  };

  // @req US-702, FR-1268
  it("shows one panel at a time with the properties of page and control", () => {
    edit();
    expect(properties()).toBe("Page");
    press("Scenes");
    expect(panels()).toEqual([panel()]);
    expect(properties()).toBeUndefined();
    click("Close Scenes");
    expect(properties()).toBe("Page");
    select();
    expect(properties()).toBe("Link panel");
    press("Palettes");
    expect(panels()).toEqual([panel()]);
    expect(heading(panel())).toBe("Palettes");
    press("Palettes");
    expect(properties()).toBe("Page");
  });

  // @req US-702, FR-1268
  it("shows the properties of a selected control in place of an open panel", () => {
    edit();
    press("Position");
    select();
    expect(properties()).toBe("Link panel");
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(pressed()).toEqual([]);
    expect(panels()).toHaveLength(1);
  });
});
