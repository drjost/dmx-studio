// Regression tests of the phone layout: room for the masters strip, the place
// a page starts at and touch areas of what is not a button.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import appRaw from "../src/App.svelte?raw";
import Masters from "../src/Masters.svelte";
import mastersRaw from "../src/Masters.svelte?raw";
import liveControlRaw from "../src/components/LiveControl.svelte?raw";
import viewBarRaw from "../src/components/ViewBar.svelte?raw";
import { phoneGrid } from "../src/lib/controlpages";
import PhoneChannels from "../src/phone/PhoneChannels.svelte";
import PhoneLive from "../src/phone/PhoneLive.svelte";
import type { Control } from "../src/protocol/Control";
import type { ScreenContext } from "../src/screens/context";
import { layout, show } from "./fixtures/show";

let view: object | undefined;

function context(): ScreenContext {
  return {
    show: show({ layouts: [layout(2)] }),
    selection: [],
    connected: true,
    send: () => {},
    open: () => {},
    select: () => {},
  } as unknown as ScreenContext;
}

beforeEach(() => localStorage.clear());
afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
});

describe("phone layout", () => {
  // @req FR-552, FR-503
  it("ends sheets at the masters strip of a sideways phone, padding and line included", () => {
    const strip = [...mastersRaw.matchAll(/\n {2}\.right \{([^}]*)\}/g)].map((m) => m[1]).join("");
    expect(strip).toContain("padding: var(--gap);");
    expect(strip).toContain("width: 96px;");
    expect(strip).toContain("border-left: 1px");
    const rail = /\.shell\.layout-phone\.tabs-rail \{([^}]*)\}/.exec(appRaw)?.[1] ?? "";
    expect(rail).toContain("--sheet-right: calc(96px + 2 * var(--gap) + 1px);");
  });

  // @req FR-503, FR-1139
  it("gives the scene choice a row of its own, so that the grand master keeps its width", () => {
    view = mount(Masters, {
      target: document.body,
      props: { show: show({}), send: () => {}, place: "bar", full: true },
    });
    flushSync();
    const bar = document.querySelector(".masters.bar") as HTMLElement;
    expect(bar.firstElementChild?.classList.contains("sceneblock")).toBe(true);
    expect(bar.querySelector("[aria-label='Grand master']")).not.toBeNull();
    const rule = (selector: string) =>
      mastersRaw.split(`\n  ${selector} {`)[1]?.split("}")[0] ?? "";
    expect(rule(".bar")).toContain("flex-wrap: wrap;");
    expect(rule(".bar > :global(.sceneblock)")).toContain("flex: 1 0 100%;");
    expect(rule(".right > :global(.sceneblock)")).toContain("width: 100%;");
  });

  // @req FR-505
  it("starts a page at its top when another page was scrolled down", () => {
    view = mount(PhoneLive, { target: document.body, props: { ctx: context() } });
    flushSync();
    const scroller = () => document.querySelector(".scroll") as HTMLElement;
    scroller().scrollTop = 200;
    expect(scroller().scrollTop).toBe(200);
    const tabs = [...document.querySelectorAll<HTMLButtonElement>("[role=tab]")];
    tabs.find((b) => b.textContent.trim() === "Page 2")?.click();
    flushSync();
    expect(scroller().scrollTop).toBe(0);
  });

  // @req NFR-020
  it("gives the colour of a fixture under Channels 44 by 44 pixels", () => {
    view = mount(PhoneChannels, { target: document.body, props: { ctx: context() } });
    flushSync();
    const swatch = document.querySelector<HTMLElement>(".colourswatch");
    expect(swatch?.style.width).toBe("44px");
    expect(swatch?.style.height).toBe("44px");
  });

  // @req NFR-020
  it("gives the sliders of a mixer and the next scene of a crossfader touch size", () => {
    const touch = /@media \(pointer: coarse\) \{([\s\S]*?)\n {2}\}/.exec(liveControlRaw)?.[1] ?? "";
    expect(touch).toMatch(/\.channels input \{[^}]*width: min\(100%, var\(--touch\)\);/);
    expect(touch).toMatch(/\.ab select \{[^}]*height: var\(--touch\);/);
  });

  // The frame scrolls sideways and so cuts off the touch area app.css adds around a button.
  // @req NFR-020, FR-1082
  it("makes the sub-views of the view bar themselves 44 pixels high on touch", () => {
    const touch = /@media \(pointer: coarse\) \{([\s\S]*?)\n {2}\}/.exec(viewBarRaw)?.[1] ?? "";
    expect(touch).toMatch(/\.vb-seg :global\(button\) \{[^}]*min-height: var\(--touch\);/);
  });

  // @req FR-504, NFR-020
  it("shows a mixer of more than three channels across the full width", () => {
    const mixer = (kind: "Rgb" | "Rgbw"): Control =>
      ({ name: kind, kind: "ColourMixer", mixer: kind, x: 1, y: 1, w: 2, h: 2 }) as Control;
    expect(phoneGrid([mixer("Rgbw")])[0]?.w).toBe(4);
    expect(phoneGrid([mixer("Rgb")])[0]?.w).toBe(2);
  });
});
