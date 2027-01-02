import { get } from "svelte/store";
import { phoneSubtitle } from "../src/lib/phone";
// Stepping through the Live pages in a circle (US-703).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ButtonActions from "../src/components/ButtonActions.svelte";
import PhoneLive from "../src/phone/PhoneLive.svelte";
import LiveScreen from "../src/screens/LiveScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { operateButton } from "../src/lib/controls";
import { functionName, midiFunctions, MidiRouter } from "../src/lib/midi";
import { onPageRequest, requestPage, type PageRequest } from "../src/lib/navigate";
import { labelOf } from "../src/lib/pages";
import type { Action } from "../src/protocol/Action";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import type { Link } from "../src/protocol/Link";
import { all, button, click, must, text } from "./fixtures/dom";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;
const stops: (() => void)[] = [];

beforeEach(() => window.localStorage.clear());
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  for (const stop of stops.splice(0)) stop();
  vi.useRealTimers();
});

const layoutOf = (...names: string[]): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: names.map((name) => ({ name, controls: [] })),
});

function open(screen: Component<{ ctx: ScreenContext }>, wide: boolean, pages: string[]) {
  const sent: ClientMessage[] = [];
  const ctx = {
    show: show({ layouts: [layoutOf(...pages)] }),
    send: (m: ClientMessage) => sent.push(m),
    layout: wide ? "wide" : "phone",
    width: wide ? 1440 : 390,
    height: 900,
    panels: wide ? "side" : "sheet",
    selection: [],
    select: () => {},
    open: () => {},
    connected: true,
    section: undefined,
  } as unknown as ScreenContext;
  mounted = mount(screen, { target: document.body, props: { ctx } });
  flushSync();
  return sent;
}

const shown = () =>
  text(document.querySelector('[role="tab"][aria-selected="true"]')) || get(phoneSubtitle);

describe.each([
  ["wide", LiveScreen, true],
  ["phone", PhoneLive, false],
])("previous and next page on the %s layout", (_, screen, wide) => {
  function step(direction: 1 | -1) {
    if (wide) click(direction === 1 ? "Next page" : "Previous page");
    else {
      requestPage({ step: direction });
      flushSync();
    }
  }
  // @req US-703, FR-1269, FR-1634
  it("offers previous and next buttons only around the wide tabs", () => {
    open(screen, wide, ["A", "B", "C"]);
    const names = all("button").map((b) => b.getAttribute("aria-label") ?? text(b));
    if (!wide) {
      expect(names).not.toContain("Previous page");
      expect(names).not.toContain("Next page");
      return;
    }
    const row = names.slice(names.indexOf("Previous page"), names.indexOf("Next page") + 1);
    expect(row).toEqual(["Previous page", "A", "B", "C", "Next page"]);
  });

  // @req US-703, FR-1270
  it("steps in a circle and sends nothing to the other devices", () => {
    const sent = open(screen, wide, ["A", "B", "C"]);
    step(-1);
    expect(shown()).toBe("C");
    step(1);
    expect(shown()).toBe("A");
    step(1);
    expect(shown()).toBe("B");
    expect(sent).toEqual([]);
  });

  // @req US-703, FR-1270
  it("stays on the only page", () => {
    open(screen, wide, ["A"]);
    step(1);
    expect(shown()).toBe("A");
    step(-1);
    expect(shown()).toBe("A");
  });

  // @req US-703, FR-1271, FR-1272
  it("steps when a button of this device asks for it", () => {
    open(screen, wide, ["A", "B", "C"]);
    requestPage({ step: -1 });
    flushSync();
    expect(shown()).toBe("C");
    requestPage({ step: 1 });
    requestPage({ step: 1 });
    flushSync();
    expect(shown()).toBe("B");
  });
});

describe("in edit mode", () => {
  // @req US-703, FR-1270
  it("changes the page being edited", () => {
    vi.useFakeTimers();
    open(LiveScreen, true, ["A", "B"]);
    button("Hold to edit this page").dispatchEvent(new Event("pointerdown", { bubbles: true }));
    vi.advanceTimersByTime(700);
    flushSync();
    click("Next page");
    expect(shown()).toBe("B");
    expect(text(document.querySelector('.viewbar [role="status"]'))).toBe("Editing page");
  });
});

const cue = (press: Action[]): Control => ({
  name: "Cue",
  kind: "Button",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  press,
});

function listen() {
  const asked: PageRequest[] = [];
  stops.push(onPageRequest((p) => asked.push(p)));
  return asked;
}

describe("Next page and Previous page as button actions", () => {
  // @req US-703, FR-1271
  it("are offered beside Go to page and label the button", () => {
    mounted = mount(ButtonActions, {
      target: document.body,
      props: { control: cue([]), layout: layoutOf("A"), show: show(), onchange: () => {} },
    });
    flushSync();
    const offered = all('[aria-label="Add action to Press"] option');
    const beside = text(must(offered.find((o) => text(o) === "Go to page")).parentElement);
    expect(beside).toContain("Next page");
    expect(beside).toContain("Previous page");
    expect(labelOf(cue([{ type: "NextPage" }]), show())).toBe("Next page");
    expect(labelOf(cue([{ type: "PreviousPage" }]), show())).toBe("Previous page");
  });

  // @req US-703, FR-1271
  it("ask this device for the page before or after and send nothing", () => {
    const asked = listen();
    const sent: ClientMessage[] = [];
    const send = (m: ClientMessage) => sent.push(m);
    operateButton(cue([{ type: "NextPage" }]), show(), [], true, send);
    operateButton(cue([{ type: "PreviousPage" }]), show(), [], true, send);
    expect(asked).toEqual([{ step: 1 }, { step: -1 }]);
    expect(sent).toEqual([]);
  });
});

describe("Next page and Previous page from a MIDI button", () => {
  const next: Link = { type: "Function", function: "NextPage" };
  const previous: Link = { type: "Function", function: "PreviousPage" };

  // @req US-703, FR-1272
  it("are functions a MIDI control can be assigned", () => {
    const functions = midiFunctions(show());
    expect(functions.find((f) => f.label === "Next page")?.link).toEqual(next);
    expect(functions.find((f) => f.label === "Previous page")?.link).toEqual(previous);
    expect(functionName(previous, show())).toBe("Previous page");
  });

  // @req US-703, FR-1272, FR-1271
  it("step once per press on the device that reads the controller", () => {
    const asked = listen();
    const sent: ClientMessage[] = [];
    const layout = layoutOf("A", "B");
    must(layout.pages[0]).controls = [cue([{ type: "NextPage" }])];
    const input = (number: number) => ({
      device: "Pad",
      kind: "Note" as const,
      channel: 1,
      number,
    });
    const router = new MidiRouter((m) => sent.push(m));
    router.update(
      show({
        layouts: [layout],
        midi_links: [
          { input: input(1), link: previous },
          { input: input(2), link: { type: "Button", layout: "Desk", control: "Cue" } },
        ],
      }),
      [],
    );
    for (const number of [1, 2]) {
      router.receive("Pad", [0x90, number, 127]);
      router.receive("Pad", [0x80, number, 0]);
    }
    expect(asked).toEqual([{ step: -1 }, { step: 1 }]);
    expect(sent).toEqual([]);
  });
});
