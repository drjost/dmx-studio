// The message bar beside other dialogs, on leaving the page, and what its
// buttons are named (ADR-0187).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import Confirm from "../src/components/Confirm.svelte";
import MasterChooser from "../src/components/MasterChooser.svelte";
import MessageBar from "../src/components/MessageBar.svelte";
import { messages, states } from "../src/lib/messages.svelte";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";
import { button, must, text } from "./fixtures/dom";

const mounted: ReturnType<typeof mount>[] = [];
const rig = (patch: Partial<State> = {}) => show({ fixtures: [], universes: [], ...patch });

function render() {
  mounted.push(mount(MessageBar, { target: document.body, props: { layout: "wide" } }));
  flushSync();
  return must(document.querySelector('[role="region"][aria-label="Messages"]'));
}
const dialog = () => document.querySelector('[role="dialog"][aria-label="History"]');
const esc = () => {
  (document.activeElement ?? document.body).dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
  );
  flushSync();
};

beforeEach(() => {
  vi.useFakeTimers();
  sessionStorage.clear();
  messages.reset();
});

afterEach(async () => {
  for (const component of mounted.splice(0)) await unmount(component);
  document.body.innerHTML = "";
  messages.reset();
  vi.useRealTimers();
});

describe("Escape with the history open", () => {
  // @req US-900, FR-1618
  it.each(["a question", "the master chooser"])(
    "closes only the history and leaves %s open behind it",
    (behind) => {
      render();
      const closed = vi.fn();
      const target = document.body;
      if (behind === "a question") {
        const props = { question: "Delete?", action: "Delete", onyes: () => {}, onno: closed };
        mounted.push(mount(Confirm, { target, props }));
      } else {
        const current = show();
        const props = {
          show: current,
          send: () => {},
          fixture: must(current.fixtures[0]),
          attribute: "Intensity" as const,
          name: "Dimmer",
          channels: [],
          onclose: closed,
        };
        mounted.push(mount(MasterChooser, { target, props }));
      }
      messages.openHistory();
      flushSync();
      expect(dialog()).not.toBeNull();
      esc();
      expect(dialog()).toBeNull();
      expect(closed).not.toHaveBeenCalled();
      esc();
      expect(closed).toHaveBeenCalledOnce();
    },
  );
});

describe("leaving the page", () => {
  const stored = () =>
    JSON.parse(sessionStorage.getItem("dmx-messages") ?? "[]") as { text: string; at: number }[];

  // @req US-900, FR-1618
  it("writes a repeat of the last second when the page is left", () => {
    messages.error("Refused");
    messages.error("Other");
    vi.advanceTimersByTime(100);
    messages.error("Refused");
    const again = Date.now();
    window.dispatchEvent(new Event("pagehide"));
    expect(stored().map((m) => m.text)).toEqual(["Refused", "Other"]);
    expect(stored()[0]?.at).toBe(again);
  });
});

describe("names and tooltips", () => {
  // @req US-899, FR-1616, FR-1617
  it("gives an emergency sign the whole state as tooltip and its name as label", () => {
    const list = states(rig({ blackout: true, output_enabled: false }), "outdated", 9);
    messages.setStates(list);
    // A hint, since no confirmation shows while the connection is lost.
    messages.hint("Next");
    const bar = render();
    for (const state of list) {
      const sign = button(state.sign, bar);
      expect(sign.getAttribute("aria-label")).toBe(state.sign);
      expect(sign.getAttribute("title")).toBe(state.text);
    }
  });

  // @req US-899, FR-1616
  it("keeps the name as tooltip of an ordinary sign", () => {
    messages.setStates(states(rig({ frozen: true, flashing_effects: ["Strobe"] })));
    messages.confirm("Saved");
    const bar = render();
    for (const name of ["Freeze", "Flash warning"]) {
      expect(button(name, bar).getAttribute("title")).toBe(name);
    }
  });

  /** The accessible name of the message button. */
  const named = (bar: Element) => {
    const message = must(bar.querySelector('[role="alert"] button, [role="status"] button'));
    const label = message.getAttribute("aria-label");
    if (label !== null) return label;
    const copy = message.cloneNode(true) as Element;
    copy.querySelectorAll('[aria-hidden="true"]').forEach((e) => e.remove());
    return text(copy);
  };

  // @req US-899, FR-1616
  it.each([
    ["countdown", (n: number) => states(rig(), "connected", n)],
    ["grand master", (n: number) => states(rig({ grand_master: n }))],
  ])("names the %s message with its present number", (_, at) => {
    messages.setStates(at(9));
    const bar = render();
    messages.setStates(at(8));
    flushSync();
    const present = must(messages.current).text;
    expect(named(bar)).toContain(present);
    expect(named(bar)).not.toMatch(/\b9( s|%)/);
  });
});

describe("symbols of the states and messages", () => {
  const symbol = (bar: Element) =>
    text(bar.querySelector('[role="alert"] button .symbol, [role="status"] button .symbol'));

  // @req US-899, FR-1482, FR-1616
  it.each([
    ["\u2713\uFE0E", () => messages.confirm("Saved")],
    ["\u24D8\uFE0E", () => messages.hint("Next")],
    ["\u25CF\uFE0E", () => messages.setStates(states(rig({ blackout: true })))],
    ["\u2744\uFE0E", () => messages.setStates(states(rig({ frozen: true })))],
    ["\u26A0\uFE0E", () => messages.setStates(states(rig({ fallback_active: true })))],
    ["\u2298", () => messages.setStates(states(rig({ refused_effects: ["Chase: a loop."] })))],
  ])("shows %s as text, not as an emoji or a close button", (expected, raise) => {
    const bar = render();
    raise();
    flushSync();
    expect(symbol(bar)).toBe(expected);
  });
});
