// Regression tests of the phone layout: room for the masters strip, the place
// a page starts at and touch areas of what is not a button.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import appRaw from "../src/App.svelte?raw";
import Masters from "../src/Masters.svelte";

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
  // @req FR-552, FR-503, FR-1635
  it("ends sheets above the footer and critical messages in both orientations", () => {
    expect(appRaw).toMatch(
      /\.shell\.layout-phone\s*\{[^}]*--sheet-bottom:\s*calc\(var\(--masters-h\)\s*\+\s*var\(--msg-h/,
    );
  });

  // @req FR-503, FR-1139, FR-1634
  it("keeps scene control out of the phone masters bar", () => {
    view = mount(Masters, {
      target: document.body,
      props: { show: show(), send: () => {}, place: "bar" },
    });
    flushSync();
    expect(document.querySelector('[aria-label="Scene"]')).toBeNull();
    expect(document.querySelector('[aria-label="Grand master"]')).not.toBeNull();
  });

  // @req FR-505
  it("starts a page at its top when another page was scrolled down", () => {
    view = mount(PhoneLive, { target: document.body, props: { ctx: context(), picker: true } });
    flushSync();
    const scroller = () => document.querySelector(".scroll") as HTMLElement;
    scroller().scrollTop = 200;
    expect(scroller().scrollTop).toBe(200);
    const picker = document.querySelector<HTMLSelectElement>('select[aria-label="Live pages"]');
    if (!picker) throw new Error("Missing Live page picker");
    picker.selectedIndex = 1;
    picker.dispatchEvent(new Event("change", { bubbles: true }));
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

// @req US-911, FR-1634
it("keeps the original position and dimensions of controls on a landscape phone", () => {
  const ctx = context();
  const desk = layout();
  const control = desk.pages[0]?.controls[0];
  if (!control) throw new Error("Missing button fixture");
  Object.assign(control, { x: 7, y: 4, w: 2, h: 1 });
  view = mount(PhoneLive, {
    target: document.body,
    props: { ctx: { ...ctx, width: 844, height: 390, show: show({ layouts: [desk] }) } },
  });
  flushSync();
  const cells = [...document.querySelectorAll<HTMLElement>(".grid .cell")];
  expect(cells.map((cell) => [cell.style.gridColumn, cell.style.gridRow])).toContainEqual([
    "7 / span 2",
    "4 / span 1",
  ]);
});
