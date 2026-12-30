// The view By control as it is drawn and operated (US-638).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { State } from "../src/protocol/State";
import { forgetSearches } from "../src/lib/viewbar";
import { desk, flows, row } from "./fixtures/bycontrol";
import { liveProps } from "./fixtures/props.svelte";

const query = { Fixtures: { fixtures: [1, 2, 3] } };
let mounted: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  localStorage.clear();
  forgetSearches();
});

function view(show: State = desk(), report = flows()) {
  const sent: ClientMessage[] = [];
  const opened: unknown[] = [];
  const props = liveProps({
    show,
    send: (m: ClientMessage) => sent.push(m),
    connected: true,
    report: { query, fixtures: report },
    onopenfixture: (fixture: number) => opened.push(fixture),
  });
  mounted = mount(SignalFlowByControl, { target: document.body, props });
  flushSync();
  return { sent, opened, props };
}

const cards = () => [...document.querySelectorAll("article")];
const card = (i: number) => cards()[i] as HTMLElement;
const names = () => cards().map((c) => c.getAttribute("aria-label"));
const text = (e: Element | undefined | null) => (e?.textContent ?? "").replace(/\s+/g, " ").trim();
function click(label: string, within: ParentNode = document.body) {
  const found = [...within.querySelectorAll("button, a")].find(
    (b) => (b.getAttribute("aria-label") ?? text(b)) === label,
  );
  if (!found) throw new Error(`no button ${label}`);
  (found as HTMLElement).click();
  flushSync();
}
/** Chooses an action of the ⋯ menu of the view bar. */
function choose(name: string) {
  click("More actions");
  click(name);
}
function type(input: Element, value: string) {
  (input as HTMLInputElement).value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

describe("the view By control", () => {
  // @req US-638, FR-1045, FR-1026
  it("watches every fixture and shows one card per control with its counts", () => {
    const { sent } = view();
    expect(sent).toContainEqual({ type: "WatchFlow", query });
    expect(names()).toEqual(["Fader 1", "Fader 9", "Warm"]);
    const first = text(cards()[0]);
    expect(first).toContain("fader · Live page 1");
    expect(first).toContain("3 outputs");
    expect(first).toContain("1 drives now");
    expect(first).toContain("2 could drive");
    expect(first).toContain("Fader 9 is higher (95%)");
    expect(document.querySelector("aside")).toBeNull();
  });

  // @req US-638, FR-1045
  it("keeps one watch while reports arrive and ends it when it is left", async () => {
    const { sent, props } = view();
    props.report = { query, fixtures: flows() };
    props.show = desk();
    flushSync();
    expect(sent).toEqual([{ type: "WatchFlow", query }]);
    await unmount(mounted as object);
    mounted = undefined;
    expect(sent.at(-1)).toEqual({ type: "WatchFlow", query: null });
  });

  // @req US-638, FR-1045
  it("operates a fader as the Live page does", () => {
    const { sent } = view();
    type(card(0).querySelector('input[type="range"]') as Element, "40");
    expect(sent).toContainEqual({ type: "SetControlLevel", control: "Fader 1", level: 40 });
    expect(sent).toContainEqual(expect.objectContaining({ type: "SetGroup", level: 40 }));
    click("Play Warm", cards()[2]);
    expect(sent).toContainEqual({ type: "RecallScene", name: "Warm" });
  });

  // @req US-638, FR-1028
  it("opens the sources of an output and goes to the fixture in By fixture", () => {
    const { opened } = view();
    click("Show all sources of Wash 2 · Intensity", cards()[0]);
    expect(text(cards()[0])).toContain("All sources of Wash 2 · Intensity · Highest wins");
    expect(text(card(0).querySelector("li.mine"))).toContain("Fader 1");
    click("change order or rule in By fixture", cards()[0]);
    expect(opened).toEqual([2]);
  });

  // @req US-638, FR-1029
  it("folds one card or all of them to the line of what they drive", () => {
    view();
    click("Collapse Fader 9");
    expect(text(cards()[1])).toContain("Drives now: Wash 2 · Intensity");
    expect(card(0).querySelector(".outputs")).not.toBeNull();
    choose("Collapse all");
    expect(document.querySelector(".outputs")).toBeNull();
    expect(text(cards()[2])).toContain("Drives nothing right now");
    choose("Expand all");
    expect(document.querySelectorAll(".outputs")).toHaveLength(3);
  });

  // @req US-638, FR-1030
  it("searches folded cards and filters their rows", () => {
    view();
    choose("Collapse all");
    const search = document.querySelector('[data-zone="search"] input') as Element;
    type(search, "U1.41");
    expect(names()).toEqual(["Fader 1", "Fader 9"]);
    expect(card(0).querySelectorAll(".out")).toHaveLength(1);
    type(search, "xyz");
    expect(text(document.body)).toContain("No control or output channel matches");
    type(search, "");
    click("Could drive 3");
    expect(names()).toEqual(["Fader 1", "Warm"]);
  });
});

describe("the view switch of Signal flow", () => {
  // @req US-638, FR-1045, FR-1028
  it("shows the cards of By control and returns to By fixture by their link", () => {
    const sent: ClientMessage[] = [];
    mounted = mount(SignalFlow, {
      target: document.body,
      props: {
        show: desk(),
        send: (m: ClientMessage) => sent.push(m),
        connected: true,
        report: { query, fixtures: flows() },
      },
    });
    flushSync();
    click("By control");
    expect(names()).toEqual(["Fader 1", "Fader 9", "Warm"]);
    expect(sent.at(-1)).toEqual({ type: "WatchFlow", query });
    click("Show all sources of Wash 2 · Intensity", card(0));
    click("change order or rule in By fixture", card(0));
    expect(text(document.querySelector('[role="tab"][aria-selected="true"]'))).toBe("By fixture");
    expect(sent.at(-1)).toEqual({ type: "WatchFlow", query });
  });
});

/** The desk with the Live labels "Stage wash" for Fader 1 and "Key light" for Fader 9. */
function labelledDesk(): State {
  const s = desk();
  const [one, nine] = s.layouts[0]?.pages[0]?.controls ?? [];
  if (!one || !nine) throw new Error("no faders");
  one.label = "Stage wash";
  one.rows = [
    {
      target: { type: "Group", name: "Front" },
      drive: { to: "Attribute", attribute: "Intensity" },
      send: 100,
    },
  ];
  nine.label = "Key light";
  return s;
}

describe("the view By control with Live labels", () => {
  // @req US-638, FR-396, FR-1027
  it("names the controls by their labels in the reason and in the list of all sources", () => {
    view(labelledDesk());
    expect(names()).toEqual(["Stage wash", "Key light", "Warm"]);
    expect.soft(text(card(0))).toContain("Key light is higher (95%)");
    click("Show all sources of Wash 2 · Intensity", card(0));
    const sources = [...card(0).querySelectorAll("li.mine, li.mine ~ li, li:has(~ li.mine)")];
    expect(sources).toHaveLength(2);
    expect.soft(text(sources[0])).toContain("Key light");
    expect.soft(text(sources[1])).toContain("Stage wash");
  });

  // @req US-638, FR-396, FR-1281
  it("names the Mute button of a card by the label and mutes by the internal name", () => {
    const { sent } = view(labelledDesk());
    click("Mute Stage wash", card(0));
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Fader 1", on: true });
  });

  // @req US-638, FR-396
  it("keeps the own name of an effect that shares a control's internal name", () => {
    const report = flows();
    report[1]?.channels[0]?.sources.push(row("Effect", "Fader 9", "Lower", 10));
    view(labelledDesk(), report);
    click("Show all sources of Wash 2 · Intensity", card(0));
    const last = card(0).querySelector("li.mine ~ li:last-child");
    expect(text(last)).toContain("Fader 9");
    expect(text(last)).not.toContain("Key light");
  });
});
