// The Signal flow view By fixture: cards, source rows, mix rules, folding,
// channel order, search and the phone (US-636, US-637, US-640).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import FlowPhoneChannel from "../src/components/FlowPhoneChannel.svelte";
import MixDefaults from "../src/screens/settings/MixDefaults.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import WhySheet from "../src/WhySheet.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import PhoneChannels from "../src/phone/PhoneChannels.svelte";
import type { ScreenContext } from "../src/screens/context";
import { explain } from "../src/lib/channelsview";
import { drawnWide } from "../src/lib/phone";
import { forgetSearches } from "../src/lib/viewbar";
import type { ChannelSource } from "../src/protocol/ChannelSource";
import type { FlowReport } from "../src/protocol/FlowReport";
import type { State } from "../src/protocol/State";
import { channel, flowReport, flowShow, source } from "./fixtures/flow";

let mounted: Record<string, unknown>[] = [];
afterEach(() => {
  mounted.forEach((m) => void unmount(m));
  mounted = [];
  document.body.innerHTML = "";
  localStorage.clear();
  forgetSearches();
});

/** Shows the channels without a source too, as with the option off (FR-1046). */
const showAll = () => localStorage.setItem("dmxstudio.flow.hideUnassigned", "off");

function view(
  props: { show?: State; report?: FlowReport; phone?: boolean; open?: () => void } = {},
) {
  const send = vi.fn();
  mounted.push(
    mount(SignalFlow, {
      target: document.body,
      props: {
        show: props.show ?? flowShow(),
        send,
        report: props.report ?? flowReport(),
        connected: true,
        phone: props.phone ?? false,
        open: props.open ?? (() => {}),
      },
    }),
  );
  flushSync();
  return send;
}

const text = (e: Element | null | undefined) => (e?.textContent ?? "").replace(/\s+/g, " ").trim();
const all = (selector: string, within: ParentNode = document.body) => [
  ...within.querySelectorAll<HTMLElement>(selector),
];
function one(selector: string, within: ParentNode = document.body): HTMLElement {
  const found = within.querySelector<HTMLElement>(selector);
  if (!found) throw new Error(`nothing matches ${selector}`);
  return found;
}
const labelled = (label: string, within?: ParentNode) => one(`[aria-label="${label}"]`, within);
function button(name: string, within: ParentNode = document.body): HTMLElement {
  const found = all("button", within).find(
    (b) => (b.getAttribute("aria-label") ?? text(b)) === name,
  );
  if (!found) throw new Error(`no button ${name}`);
  return found;
}
function press(element: HTMLElement) {
  element.click();
  flushSync();
}
/** Chooses an action of the ⋯ menu of the view bar. */
function choose(name: string) {
  press(button("More actions"));
  press(button(name));
}
function search(value: string) {
  const field = one('[data-zone="search"] input') as HTMLInputElement;
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}
function drag(from: Element, to: Element) {
  for (const [type, target] of [
    ["dragstart", from],
    ["dragover", to],
    ["drop", to],
    ["dragend", from],
  ] as const) {
    target.dispatchEvent(new Event(type, { bubbles: true, cancelable: true }));
    flushSync();
  }
}
const cards = () => all("article").map((a) => a.getAttribute("aria-label"));
const card = (name: string) => labelled(name);
const rows = (name: string) => all("li.source", card(name));
const channels = (fixture: string) =>
  all("section[aria-label]", card(fixture)).map((s) => s.getAttribute("aria-label"));

const commands = (send: ReturnType<typeof view>) =>
  send.mock.calls.map((c) => c[0]).filter((m) => m.type !== "WatchFlow");

describe("Signal flow By fixture: fixture cards", () => {
  // @req US-636, FR-1032
  it("shows one card per patched fixture and no list beside them, watching every fixture", () => {
    const send = view();
    expect(send).toHaveBeenCalledWith({
      type: "WatchFlow",
      query: { Fixtures: { fixtures: [1, 2, 3] } },
    });
    expect(document.querySelector("aside")).toBeNull();
    expect(cards()).toEqual(["Wash 1", "Wash 2", "Hazer"]);
    const head = text(one("header", card("Wash 2")));
    for (const part of ["Wash 2", "LED PAR RGBW", "Front wash", "U1 · 41–42", "2 channels"]) {
      expect(head).toContain(part);
    }
    press(button("Mute Wash 2", card("Wash 2")));
    press(button("Solo Wash 2", card("Wash 2")));
    expect(commands(send)).toEqual([
      { type: "SetMute", target: { kind: "Fixture", id: 2 }, on: true },
      { type: "SetSolo", target: { kind: "Fixture", id: 2 }, on: true },
    ]);
  });

  // @req US-636, FR-1032
  it("sums up a folded fixture in one line", () => {
    view();
    press(button("Collapse Wash 2"));
    expect(text(card("Wash 2"))).toContain("Intensity 80% from Fader 1 · Red 100% from Scenes");
    expect(channels("Wash 2")).toEqual([]);
    press(button("Show the channels of Wash 2"));
    expect(channels("Wash 2")).toEqual(["Wash 2 · Intensity", "Wash 2 · Red"]);
  });

  // @req US-636, FR-1032
  it("switches between By fixture and By control in the header", () => {
    view();
    const tab = (name: string) => all('[role="tab"]').find((t) => text(t) === name) as HTMLElement;
    expect(tab("By fixture").getAttribute("aria-selected")).toBe("true");
    press(tab("By control"));
    expect(tab("By control").getAttribute("aria-selected")).toBe("true");
    expect(all("article").map((a) => a.getAttribute("aria-label"))).not.toContain("Wash 2");
  });
});

describe("Signal flow By fixture: source rows", () => {
  // @req US-636, FR-1016
  it("lists the sources of a channel as rows with via, sent, level and state", () => {
    view();
    const [first, second] = rows("Wash 2 · Intensity").map(text);
    for (const part of ["Fader 1", "fader", "via Front wash · Dimmer", "90%", "80%", "counts"]) {
      expect(first).toContain(part);
    }
    for (const part of ["Fader 9", "30%", "lower"]) expect(second).toContain(part);
    const [sceneRow, effect] = rows("Wash 2 · Red").map(text);
    expect(sceneRow).toContain("Scenes · Warm look");
    expect(effect).toContain("Breathe");
    expect(effect).toContain("not sending");
  });

  // @req US-636, FR-1016
  it("pins the value set by hand on top, with a lock and without move buttons", () => {
    view();
    const [hand, under] = rows("Hazer · Intensity");
    expect(text(hand as Element)).toContain("Set by hand");
    expect(hand?.querySelector(".lock")).not.toBeNull();
    expect(all("button", hand)).toEqual([]);
    expect(hand?.getAttribute("draggable")).not.toBe("true");
    expect(text(under as Element)).toContain("by hand wins");
  });

  // @req US-636, US-637, FR-396, FR-720, FR-1016, FR-1018, FR-1043
  it("shows a linked control's Live label and moves it by its original source key", () => {
    const show = flowShow();
    const pages = show.layouts[0]?.pages;
    const fader = pages?.[0]?.controls[0];
    if (!pages || !fader) throw new Error("Missing Live fader");
    fader.label = "Stage wash";
    fader.linked = true;
    pages.push({ name: "Encore", controls: [{ ...fader }] });
    const send = view({ show });
    const name = "Wash 2 · Intensity";
    const sources = rows(name);
    expect(sources).toHaveLength(2);
    const [first, second] = sources as [HTMLElement, HTMLElement];
    expect(text(second)).toContain("Fader 9");
    for (const part of ["Page 1", "Encore", "Stage wash"]) {
      expect.soft(text(first)).toContain(part);
    }
    drag(second, first);
    expect(commands(send)).toEqual([
      {
        type: "MoveSource",
        fixture: 2,
        attribute: "Intensity",
        source: { kind: "Control", name: "Fader 9" },
        before: { kind: "Control", name: "Fader 1", group: "Front wash", channel: "Dimmer" },
      },
    ]);
    press(button("Collapse Wash 2 · Intensity"));
    expect(text(card(name))).toContain("Stage wash");
  });

  // @req US-636, US-886, FR-1043
  it("moves a row with its move up and move down buttons", () => {
    const send = view();
    press(button("Raise the priority of Fader 9", card("Wash 2 · Intensity")));
    press(button("Lower the priority of Fader 1", card("Wash 2 · Intensity")));
    const viaKey = { kind: "Control", name: "Fader 1", group: "Front wash", channel: "Dimmer" };
    const nine = { kind: "Control", name: "Fader 9" };
    expect(commands(send)).toEqual([
      { type: "MoveSource", fixture: 2, attribute: "Intensity", source: nine, before: viaKey },
      { type: "MoveSource", fixture: 2, attribute: "Intensity", source: viaKey },
    ]);
  });

  // @req US-636, US-886, FR-1043
  it("moves a row by dragging it, only within its channel", () => {
    const send = view();
    const [first, second] = rows("Wash 2 · Intensity") as [HTMLElement, HTMLElement];
    drag(second, rows("Wash 2 · Red")[0] as Element);
    expect(commands(send)).toEqual([]);
    drag(second, first);
    expect(commands(send)).toEqual([
      {
        type: "MoveSource",
        fixture: 2,
        attribute: "Intensity",
        source: { kind: "Control", name: "Fader 9" },
        before: { kind: "Control", name: "Fader 1", group: "Front wash", channel: "Dimmer" },
      },
    ]);
  });

  // @req FR-347, FR-1016
  it("keeps sources that send nothing out of the Why sheet's list of senders", () => {
    const red = flowReport().fixtures[1]?.channels[1];
    expect(red && explain(red).sources.map((s) => s.text)).toEqual(["Warm look"]);
  });
});

describe("Signal flow By fixture: mix rule", () => {
  // @req US-640, FR-1017
  it("offers the six rules with an explanation, the default of the type and the output", () => {
    const open = vi.fn();
    view({ open });
    const dimmer = card("Wash 2 · Intensity");
    const choice = labelled("Mix rule of Wash 2 · Intensity", dimmer) as HTMLSelectElement;
    expect([...choice.options].map((o) => o.textContent)).toEqual([
      "Top of list wins",
      "Last changed wins",
      "Highest wins",
      "Lowest wins",
      "Add up",
      "Average",
    ]);
    expect(choice.value).toBe("Highest");
    expect(text(dimmer)).toContain("The highest value wins; a higher row wins a tie.");
    expect(text(dimmer)).toContain("Default for Intensity");
    for (const part of ["Ch 1", "U1 · 41", "204", "no processing"]) {
      expect(text(dimmer)).toContain(part);
    }
    press(button("Mix defaults", dimmer));
    expect(open).toHaveBeenCalledWith("Settings", "Mix");
  });

  // @req US-640, FR-1038, FR-1039
  it("sets a rule on the channel and applies it to all fixtures of the type", () => {
    const send = view();
    const dimmer = card("Wash 2 · Intensity");
    const choice = labelled("Mix rule of Wash 2 · Intensity", dimmer) as HTMLSelectElement;
    choice.value = "Lowest";
    choice.dispatchEvent(new Event("change", { bubbles: true }));
    flushSync();
    press(button("Apply to all LED PAR RGBW · Intensity", dimmer));
    expect(commands(send)).toEqual([
      { type: "SetChannelRule", fixture: 2, attribute: "Intensity", rule: "Lowest" },
      { type: "ApplyRuleToType", fixture: 2, attribute: "Intensity" },
    ]);
    expect(all("button", dimmer).map(text)).not.toContain("Back to default");
  });

  // @req US-640, FR-1017, FR-1038
  it("offers Back to default on a channel with a rule of its own", () => {
    const send = vi.fn();
    const report = flowReport();
    Object.assign(report.fixtures[1]?.channels[0] ?? {}, {
      mix_rule: "Lowest",
      default_rule: false,
    });
    mounted.push(
      mount(SignalFlow, {
        target: document.body,
        props: { show: flowShow(), send, report, connected: true },
      }),
    );
    flushSync();
    const dimmer = card("Wash 2 · Intensity");
    expect(text(dimmer)).toContain("Set on this channel");
    press(button("Back to default", dimmer));
    expect(commands(send)).toEqual([
      { type: "SetChannelRule", fixture: 2, attribute: "Intensity", rule: null },
    ]);
  });

  // @req US-640, FR-1037
  it("shows the mix default of each channel type in Settings and changes it", () => {
    const send = vi.fn();
    mounted.push(mount(MixDefaults, { target: document.body, props: { show: flowShow(), send } }));
    flushSync();
    const names = ["Intensity", "Colour", "Position", "Beam, gobo and focus", "Everything else"];
    const choices = names.map((n) => labelled(`Default rule for ${n}`) as HTMLSelectElement);
    expect(choices.map((c) => c.value)).toEqual([
      "Highest",
      "Latest",
      "Latest",
      "Latest",
      "Latest",
    ]);
    const colour = choices[1] as HTMLSelectElement;
    colour.value = "Top";
    colour.dispatchEvent(new Event("change", { bubbles: true }));
    expect(send).toHaveBeenCalledWith({
      type: "SetMixDefault",
      channel_type: "Colour",
      rule: "Top",
    });
  });
});

describe("Signal flow By fixture: folding and channel order", () => {
  // @req US-637, FR-1018
  it("folds a channel to the source that counts", () => {
    view();
    press(button("Collapse Wash 2 · Intensity"));
    const dimmer = card("Wash 2 · Intensity");
    expect(rows("Wash 2 · Intensity")).toEqual([]);
    for (const part of ["Fader 1", "via Front wash · Dimmer", "80%", "+1 more"]) {
      expect(text(dimmer)).toContain(part);
    }
    press(button("+1 more", dimmer));
    expect(rows("Wash 2 · Intensity")).toHaveLength(2);
  });

  // @req US-637, FR-1019
  it("folds and unfolds every fixture card", () => {
    showAll();
    view();
    choose("Collapse all");
    expect(all("article section[aria-label]")).toEqual([]);
    choose("Expand all");
    expect(all("article section[aria-label]")).toHaveLength(5);
  });

  // @req US-637, FR-1020
  it("shows the channels in the order stored for the fixture type", () => {
    showAll();
    view({ show: flowShow({ channel_orders: { "LED PAR RGBW": ["Red", "Intensity"] } }) });
    expect(channels("Wash 1")).toEqual(["Wash 1 · Red", "Wash 1 · Intensity"]);
    expect(channels("Wash 2")).toEqual(["Wash 2 · Red", "Wash 2 · Intensity"]);
  });

  // @req US-637, FR-1020
  it("reorders the channels of a fixture type with the buttons and the handle", () => {
    showAll();
    const send = view();
    press(button("Move Red up", card("Wash 2 · Red")));
    drag(one(".handle", card("Wash 1 · Red")), card("Wash 1 · Intensity"));
    const message = {
      type: "SetChannelOrder",
      fixture_type: "LED PAR RGBW",
      channels: ["Red", "Intensity"],
    };
    expect(commands(send)).toEqual([message, message]);
  });
});

describe("Signal flow By fixture: search", () => {
  // @req US-637, FR-1021, FR-1022
  it.each(["U1.42", "U1 42", "u1:42"])("finds the channel at the address %s", (query) => {
    view();
    search(query);
    expect(cards()).toEqual(["Wash 2"]);
    expect(channels("Wash 2")).toEqual(["Wash 2 · Red"]);
    expect(text(one(".count"))).toBe("1 fixture matches");
  });

  // @req US-637, FR-1021, FR-1022
  it("finds a number as address and inside names, and highlights it", () => {
    view();
    search("42");
    expect(cards()).toEqual(["Wash 2", "Hazer"]);
    expect(channels("Wash 2")).toEqual(["Wash 2 · Red"]);
    expect(all("mark", card("Hazer")).map(text)).toContain("42");
    expect(text(one(".count"))).toBe("2 fixtures match");
  });

  // @req US-637, FR-1021, FR-1022
  it("opens folded fixtures and channels that match the group channel of a source", () => {
    view();
    press(button("Collapse Wash 2 · Intensity"));
    choose("Collapse all");
    search("front wash · dim");
    expect(cards()).toEqual(["Wash 2"]);
    expect(rows("Wash 2 · Intensity")).toHaveLength(2);
    expect(all("mark").length).toBeGreaterThan(0);
  });

  // @req US-637, FR-1022
  it("says when nothing matches", () => {
    view();
    search("xyz");
    expect(cards()).toEqual([]);
    expect(text(document.body)).toContain("No fixture, channel or source matches “xyz”");
  });
});

describe("Signal flow By fixture: channels without a source", () => {
  const option = () =>
    all("label")
      .find((l) => text(l) === "Hide channels without a source")
      ?.querySelector("input") as HTMLInputElement;

  /** Wash 1 has no source at all, Wash 2 none on Red. */
  function partly(): FlowReport {
    const report = flowReport();
    Object.assign(report.fixtures[1]?.channels[1] ?? {}, { sources: [] });
    return report;
  }

  // @req US-636, FR-1046
  it("hides them by default and says on each card how many are hidden", () => {
    view({ report: partly() });
    expect(option().checked).toBe(true);
    expect(cards()).toEqual(["Wash 1", "Wash 2", "Hazer"]);
    expect(channels("Wash 1")).toEqual([]);
    expect(text(card("Wash 1"))).toContain("2 channels without a source hidden");
    expect(text(card("Wash 1"))).not.toContain("nothing sends");
    expect(button("Show the channels of Wash 1").hasAttribute("disabled")).toBe(true);
    expect(channels("Wash 2")).toEqual(["Wash 2 · Intensity"]);
    expect(text(card("Wash 2").lastElementChild)).toBe("1 channel without a source hidden");
    // A value set by hand is a source.
    expect(channels("Hazer")).toEqual(["Hazer · Intensity"]);
    expect(text(card("Hazer"))).not.toContain("hidden");
  });

  // @req US-636, FR-1046
  it("leaves them out of the folded line, too", () => {
    view({ report: partly() });
    press(button("Collapse Wash 2"));
    expect(text(card("Wash 2"))).toContain("Intensity 80% from Fader 1");
    expect(text(card("Wash 2"))).not.toContain("Red");
    expect(text(card("Wash 2"))).toContain("1 channel without a source hidden");
  });

  // @req US-636, FR-1046
  it("shows them when turned off and remembers the choice", () => {
    view({ report: partly() });
    press(option());
    expect(channels("Wash 1")).toEqual(["Wash 1 · Intensity", "Wash 1 · Red"]);
    expect(channels("Wash 2")).toEqual(["Wash 2 · Intensity", "Wash 2 · Red"]);
    expect(text(document.body)).not.toContain("without a source hidden");
    mounted.forEach((m) => void unmount(m));
    mounted = [];
    document.body.innerHTML = "";
    view({ report: partly() });
    expect(option().checked).toBe(false);
    expect(channels("Wash 1")).toHaveLength(2);
  });

  // @req US-636, FR-1046
  it("does not find hidden channels in a search", () => {
    view({ report: partly() });
    search("U1.42");
    expect(cards()).toEqual([]);
    search("wash 1");
    expect(cards()).toEqual(["Wash 1"]);
    expect(channels("Wash 1")).toEqual([]);
    press(option());
    search("U1.42");
    expect(channels("Wash 2")).toEqual(["Wash 2 · Red"]);
  });

  // @req US-636, FR-1046
  it("moves a channel past a hidden one", () => {
    const parts = ["Intensity", "Green", "Red"] as const;
    const show = flowShow();
    Object.assign(show.fixtures[1] ?? {}, { channels: [...parts] });
    const report = flowReport();
    const wash = report.fixtures[1];
    wash?.channels.splice(1, 0, channel("Green", 43, 0, []));
    const send = view({ show, report });
    expect(button("Move Red down", card("Wash 2 · Red")).hasAttribute("disabled")).toBe(true);
    press(button("Move Red up", card("Wash 2 · Red")));
    expect(commands(send)).toEqual([
      {
        type: "SetChannelOrder",
        fixture_type: "LED PAR RGBW",
        channels: ["Red", "Intensity", "Green"],
      },
    ]);
  });

  // @req US-636, FR-1046, FR-1031
  it("hides them on a phone as well", () => {
    view({ report: partly(), phone: true });
    expect(channels("Wash 1")).toEqual([]);
    expect(text(card("Wash 1"))).toContain("2 channels without a source hidden");
    expect(channels("Wash 2")).toEqual(["Wash 2 · Intensity"]);
  });
});

describe("Signal flow on a phone", () => {
  // @req US-636, FR-1031
  it("shows each channel folded, read-only, and opens its rows on a tap", () => {
    view({ phone: true });
    const dimmer = card("Wash 2 · Intensity");
    for (const part of ["Fader 1", "80%", "Highest wins", "+1 more"]) {
      expect(text(dimmer)).toContain(part);
    }
    expect(rows("Wash 2 · Intensity")).toEqual([]);
    press(button("+1 more", dimmer));
    expect(rows("Wash 2 · Intensity")).toHaveLength(2);
    expect(document.querySelector("select")).toBeNull();
    expect(document.querySelector('[draggable="true"]')).toBeNull();
    const names = all("button").map((b) => b.getAttribute("aria-label") ?? text(b));
    expect(names.filter((n) => /priority|^Move|Back to default|Apply to all/.test(n))).toEqual([]);
  });

  // @req US-636, FR-1031
  it("folds a channel of the Why sheet to the source that counts", () => {
    const channel = flowReport().fixtures[1]?.channels[0];
    if (!channel) throw new Error("no channel");
    mounted.push(
      mount(FlowPhoneChannel, {
        target: document.body,
        props: { show: flowShow(), channel, name: "Intensity" },
      }),
    );
    flushSync();
    expect(text(document.body)).toContain("Highest wins");
    press(button("+1 more"));
    expect(all("li.source")).toHaveLength(2);
    expect(document.querySelector('[draggable="true"]')).toBeNull();
  });

  // @req FR-1031
  it("draws Signal flow in the phone's own layout, not the wide one", () => {
    expect(drawnWide("Signal flow")).toBe(false);
    expect(drawnWide("Effects")).toBe(false);
    expect(drawnWide("Live")).toBe(true);
    expect(drawnWide(undefined)).toBe(false);
  });
});

/** The controls of the first Live page. */
function liveControls(show: State) {
  const controls = show.layouts[0]?.pages[0]?.controls;
  if (!controls?.[0]) throw new Error("Missing Live fader");
  return { controls, fader: controls[0] };
}

describe("Signal flow By fixture: the names of controls", () => {
  // @req US-636, FR-396, FR-347
  it("names a control by its Live label in the desktop Why sheet", () => {
    const show = flowShow();
    liveControls(show).fader.label = "Stage wash";
    mounted.push(
      mount(WhySheet, {
        target: document.body,
        props: {
          show,
          universe: 1,
          fader: { addresses: [41], attribute: "Intensity", max: 255, fixtures: [2] },
          flow: flowReport(),
          report: undefined,
          mode: "side",
          send: vi.fn(),
          onsignalflow: () => {},
          onclose: () => {},
        },
      }),
    );
    flushSync();
    const senders = all(".sources li .grow").map(text);
    expect(senders).toEqual(["Stage wash", "Fader 9"]);
  });

  // @req US-636, FR-396, FR-1281
  it("names the Mute button of a row by the Live label and mutes by the internal name", () => {
    const show = flowShow();
    const { fader } = liveControls(show);
    fader.label = "Stage wash";
    fader.rows = [
      {
        target: { type: "Group", name: "Front wash" },
        drive: { to: "Attribute", attribute: "Intensity" },
        send: 100,
      },
    ];
    const send = view({ show });
    const row = rows("Wash 2 · Intensity")[0] as HTMLElement;
    expect(text(row)).toContain("Stage wash");
    press(button("Mute Stage wash", row));
    expect(commands(send)).toEqual([{ type: "SetControlMute", control: "Fader 1", on: true }]);
  });

  // @req US-636, FR-396
  it("falls back to the internal name where the label is only white space", () => {
    const show = flowShow();
    liveControls(show).fader.label = "   ";
    view({ show });
    expect(text(rows("Wash 2 · Intensity")[0])).toContain("Fader 1");
    press(button("Collapse Wash 2 · Intensity"));
    expect(text(card("Wash 2 · Intensity"))).toContain("Fader 1");
  });

  // @req US-636, FR-396, FR-1043
  it("keeps two controls with equal labels apart by their internal keys", () => {
    const show = flowShow();
    const { controls, fader } = liveControls(show);
    fader.label = "Wash";
    controls.push({ ...fader, name: "Fader 9", x: 2 });
    const send = view({ show });
    for (const row of rows("Wash 2 · Intensity")) expect(text(row)).toContain("Wash");
    const [first, second] = rows("Wash 2 · Intensity") as [HTMLElement, HTMLElement];
    drag(second, first);
    expect(commands(send)).toEqual([
      {
        type: "MoveSource",
        fixture: 2,
        attribute: "Intensity",
        source: { kind: "Control", name: "Fader 9" },
        before: { kind: "Control", name: "Fader 1", group: "Front wash", channel: "Dimmer" },
      },
    ]);
  });

  // @req US-636, FR-396
  it("keeps the own name of a scene or effect that shares a control's internal name", () => {
    const show = flowShow();
    liveControls(show).fader.label = "Stage wash";
    const report = flowReport();
    Object.assign(report.fixtures[1]?.channels[1] ?? {}, {
      sources: [
        source("Fader 1", "Counts", 100, { kind: "Scene", key: { kind: "Scenes" } }),
        source("Fader 1", "Lower", 50, {
          kind: "Effect",
          key: { kind: "Effect", name: "Fader 1" },
        }),
      ],
    });
    view({ show, report });
    const [scene, effect] = rows("Wash 2 · Red").map(text);
    expect(scene).toContain("Scenes · Fader 1");
    expect(effect).toContain("Fader 1");
    expect(effect).not.toContain("Stage wash");
  });

  // @req US-636, FR-396, FR-1032
  it("shows the Live label in the line of a folded fixture", () => {
    const show = flowShow();
    liveControls(show).fader.label = "Stage wash";
    view({ show });
    press(button("Collapse Wash 2"));
    expect(text(card("Wash 2"))).toContain("Intensity 80% from Stage wash · Red 100% from Scenes");
  });
});

/** The source texts under the faders of the desktop Channels view, by DMX address. */
function channelsSources(label: string, sources: ChannelSource[]) {
  const show = flowShow();
  liveControls(show).fader.label = label;
  const values = new Array<number>(512).fill(0);
  mounted.push(
    mount(ChannelsScreen, {
      target: document.body,
      props: {
        ctx: {
          show,
          send: () => {},
          layout: "wide",
          width: 1440,
          height: 900,
          panels: "side",
          selection: [],
          select: () => {},
          open: () => {},
          flow: undefined,
          channels: { universe: 1, before: values, output: values, sources },
          connected: true,
        } as unknown as ScreenContext,
      },
    }),
  );
  flushSync();
  return (address: number) =>
    text(
      one(`input[aria-label^="Channel ${address} "]`)
        .closest("div.chan")
        ?.querySelector("button.src"),
    );
}

describe("Channels view: the source under a fader", () => {
  const control: ChannelSource = { address: 41, kind: "Control", name: "Fader 1", group: null };

  // @req US-636, FR-396, FR-338
  it("names a control by its Live label", () => {
    const under = channelsSources("Stage wash", [control]);
    expect(under(41)).toBe("Stage wash");
  });

  // @req US-636, FR-396, FR-338
  it("names a control by its internal name where the label is blank", () => {
    const under = channelsSources("   ", [control]);
    expect(under(41)).toBe("Fader 1");
  });

  // @req US-636, FR-396, FR-338
  it("keeps the own name of a scene or effect that shares a control's internal name", () => {
    const under = channelsSources("Stage wash", [
      { address: 21, kind: "Scene", name: "Fader 1", group: null },
      { address: 42, kind: "Effect", name: "Fader 1", group: null },
    ]);
    expect(under(21)).toBe("Scene Fader 1");
    expect(under(42)).toBe("Fader 1");
  });
});

/** Opens the phone's "Why this value?" sheet of a channel, with all its rows. */
function phoneWhy(channelName: string, report = flowReport()) {
  const show = flowShow();
  liveControls(show).fader.label = "Stage wash";
  const values = new Array<number>(512).fill(0);
  mounted.push(
    mount(PhoneChannels, {
      target: document.body,
      props: {
        ctx: {
          show,
          send: () => {},
          selection: [],
          connected: true,
          channels: { universe: 1, before: values, output: values, sources: [] },
          flow: report,
          open: () => {},
        } as unknown as ScreenContext,
      },
    }),
  );
  flushSync();
  press(button(`Why does ${channelName} have this value?`));
  press(button("+1 more"));
  return all("li.source").map(text);
}

describe("the phone Why sheet: the names of sources", () => {
  // @req FR-347, FR-396
  it("names a control by its Live label", () => {
    const [counting] = phoneWhy("Intensity 41");
    expect(counting).toContain("Stage wash");
    expect(counting).not.toContain("Fader 1");
  });

  // @req FR-347, FR-396
  it("keeps the own name of a scene or effect that shares a control's internal name", () => {
    const report = flowReport();
    Object.assign(report.fixtures[1]?.channels[1] ?? {}, {
      sources: [
        source("Fader 1", "Counts", 100, { kind: "Scene", key: { kind: "Scenes" } }),
        source("Fader 1", "Lower", 50, {
          kind: "Effect",
          key: { kind: "Effect", name: "Fader 1" },
        }),
      ],
    });
    const [scene, effect] = phoneWhy("Red 42", report);
    expect(scene).toContain("Scenes · Fader 1");
    expect(effect).toContain("Fader 1");
    expect(effect).not.toContain("Stage wash");
  });
});
