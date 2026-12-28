// The control the operator moves follows the operator (US-852, FR-1506).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createHold } from "../src/lib/hold.svelte";
import Masters from "../src/Masters.svelte";
import { show } from "./fixtures/show";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const release = () => window.dispatchEvent(new Event("pointerup"));

describe("held position", () => {
  // @req FR-1506
  it("shows the operator's position while moving, whatever the server says", () => {
    let server = 0;
    const hold = createHold();
    hold.move("a", 50, () => server);

    server = 20;
    vi.advanceTimersByTime(5000);
    expect(hold.show("a", server)).toBe(50);
    expect(hold.show("b", server)).toBe(20);
    release();
    vi.advanceTimersByTime(1000);
  });

  // @req FR-1506
  it("shows the server's position once it has confirmed the last one", () => {
    let server = 10;
    const hold = createHold();
    hold.move("a", 50, () => server);
    release();
    server = 50;

    vi.advanceTimersByTime(300);
    server = 70;

    expect(hold.show("a", server)).toBe(70);
  });

  // @req FR-1506
  it("ignores older positions that pass the last one on the way", () => {
    let server = 0;
    const hold = createHold();
    hold.move("a", 40, () => server);
    release();

    // Echoes of the way up and back down again.
    for (const echo of [40, 60, 80, 60]) {
      server = echo;
      vi.advanceTimersByTime(50);
      expect(hold.show("a", server)).toBe(40);
    }
    vi.advanceTimersByTime(1000);
  });

  // @req FR-1506
  it("shows the server's position 1 s after release without a confirmation", () => {
    const hold = createHold();
    hold.move("a", 50, () => 10);
    release();

    vi.advanceTimersByTime(900);
    expect(hold.show("a", 10)).toBe(50);
    vi.advanceTimersByTime(100);
    expect(hold.show("a", 10)).toBe(10);
  });

  // @req FR-1506, US-852
  it("keeps the grand master fader under the finger", () => {
    const view = mount(Masters, {
      target: document.body,
      props: { show: show({ grand_master: 100 }), send: () => {}, place: "top" },
    });
    const fader = document.querySelector('input[type="range"]') as HTMLInputElement;
    fader.value = "30";
    fader.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();

    expect(fader.value).toBe("30");
    fader.dispatchEvent(new Event("change", { bubbles: true }));
    vi.advanceTimersByTime(1100);
    flushSync();
    expect(fader.value).toBe("100");
    void unmount(view);
  });
});
