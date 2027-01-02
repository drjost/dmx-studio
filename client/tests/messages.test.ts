import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import MessageBar from "../src/components/MessageBar.svelte";
import { divideBar, messages, states } from "../src/lib/messages.svelte";
import type { Status } from "../src/lib/connection";
import type { NodeList } from "../src/protocol/NodeList";
import type { State } from "../src/protocol/State";
import { fixture, show } from "./fixtures/show";
import { button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;
const rig = (patch: Partial<State> = {}) => show({ fixtures: [], universes: [], ...patch });

/** `measure` replaces what the DOM cannot measure in a test: sign widths, in their order, and bar. */
function render(
  layout: "wide" | "phone" = "wide",
  measure?: { widths: number[]; width: number; history?: number; action?: number },
) {
  const props = { layout, measure: measure as never };
  mounted = mount(MessageBar, { target: document.body, props });
  flushSync();
  return must(document.querySelector('[role="region"][aria-label="Messages"]'));
}

const LIVE = '[role="status"], [role="alert"], [aria-live]';

/** What a screen reader is told by live regions: their text and labels, without the hidden. */
const announced = (selector = LIVE) =>
  [...document.querySelectorAll(selector)]
    .filter((live) => live.getAttribute("aria-live") !== "off")
    .map((live) => {
      const copy = live.cloneNode(true) as Element;
      copy.querySelectorAll('[aria-hidden="true"], [aria-live="off"]').forEach((e) => e.remove());
      const labels = [copy, ...copy.querySelectorAll("[aria-label]")];
      return [text(copy), ...labels.map((e) => e.getAttribute("aria-label") ?? "")]
        .join(" ")
        .trim();
    })
    .join(" ")
    .trim();

function state(id: string, label: string, emergency = false) {
  return { id, kind: "state" as const, text: label, sign: label, emergency, at: Date.now() };
}

beforeEach(() => {
  vi.useFakeTimers();
  sessionStorage.clear();
  messages.reset();
});

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  messages.reset();
  vi.useRealTimers();
});

describe("one message bar", () => {
  // @req US-899, FR-1613, FR-1615
  it("shows one confirmation in the persistent wide bar for exactly four seconds", () => {
    const bar = render();
    expect(bar).not.toBeNull();
    messages.confirm("State saved");
    flushSync();
    expect(text(bar)).toContain("State saved");
    expect(bar.querySelector("button.message")).not.toBeNull();
    expect(announced('[role="status"]')).toBe("State saved");
    expect(document.querySelectorAll('[role="dialog"], .notice, .toast')).toHaveLength(0);
    vi.advanceTimersByTime(3999);
    expect(messages.current?.text).toBe("State saved");
    vi.advanceTimersByTime(1);
    expect(messages.current).toBeNull();
    expect(document.querySelector('[role="region"][aria-label="Messages"]')).toBe(bar);
  });

  // @req US-899, FR-1613, FR-1614
  it("keeps a refused action until its message is pressed and never replays it", () => {
    const bar = render();
    messages.error("Address is outside the universe");
    vi.advanceTimersByTime(60_000);
    flushSync();
    expect(text(bar)).toContain("Address is outside the universe");
    expect(bar.querySelector("button.message")).not.toBeNull();
    expect(announced('[role="alert"]')).toBe("Address is outside the universe");
    messages.press();
    flushSync();
    expect(text(bar)).not.toContain("Address is outside the universe");
    messages.confirm("Done");
    vi.advanceTimersByTime(4000);
    expect(messages.current).toBeNull();
  });

  // @req US-899, FR-1614
  it("returns interrupted hints and errors newest first, except ones pressed away", () => {
    messages.hint("First");
    messages.error("Second");
    messages.hint("Third");
    expect(messages.current?.text).toBe("Third");
    messages.press();
    expect(messages.current?.text).toBe("Second");
    messages.press();
    expect(messages.current?.text).toBe("First");
    messages.press();
    expect(messages.current).toBeNull();
  });

  // @req US-899, FR-1613
  it("shows meaning, full tooltip and at most one action for a long message", () => {
    const bar = render();
    const run = vi.fn();
    const full = "A very long message about a universe without a node that needs action";
    messages.hint(full, { label: "Universe settings", run });
    flushSync();
    expect(announced('[role="status"]')).toBe(full);
    expect(must(bar.querySelector("button.message")).getAttribute("title")).toBe(full);
    expect(button("Universe settings", bar)).toBeDefined();
    expect(bar.querySelectorAll("button.message")).toHaveLength(1);
    click("Universe settings", bar);
    expect(run).toHaveBeenCalledOnce();
  });

  // @req US-899, FR-1615
  it.each([
    "State saved",
    "State recalled",
    "No state saved",
    "Page added",
    "Layout added",
    "Definition stored",
    "Step added",
    "Project added",
  ])("shows %s as a four second confirmation", (label) => {
    messages.confirm(label);
    expect(messages.current).toMatchObject({ kind: "confirm", text: label });
    vi.advanceTimersByTime(4000);
    expect(messages.current).toBeNull();
  });

  // @req US-899, FR-1616
  it("keeps output off as a sign after pressing and restores its message from that sign", () => {
    const bar = render();
    messages.setStates([state("output", "Output off", true)]);
    expect(messages.current?.text).toBe("Output off");
    messages.press();
    flushSync();
    expect(messages.current).toBeNull();
    expect(button("Output off", bar)).toBeDefined();
    messages.showState("output");
    expect(messages.current?.text).toBe("Output off");
    messages.setStates([]);
    flushSync();
    expect(messages.current).toBeNull();
    expect(text(bar)).not.toContain("Output off");
  });

  // @req US-899, FR-1617
  it("interrupts an error on connection loss and restores it when connection returns", () => {
    messages.error("Change refused");
    messages.setStates([state("connection", "Connection to the server lost", true)]);
    expect(messages.current?.text).toContain("Connection to the server lost");
    messages.setStates([]);
    expect(messages.current?.text).toBe("Change refused");
  });

  // @req US-899, FR-1617
  it("lets a confirmation replace Blackout while retaining its named sign, then restores Blackout", () => {
    const bar = render();
    messages.setStates([state("blackout", "Blackout", true)]);
    messages.confirm("State saved");
    flushSync();
    expect(messages.current?.text).toBe("State saved");
    expect(button("Blackout", bar)).toBeDefined();
    vi.advanceTimersByTime(4000);
    expect(messages.current?.text).toBe("Blackout");
  });
});

describe("states from the show", () => {
  // @req US-899, FR-1616
  it.each([
    ["fallback", { fallback_active: true }, "Fallback look", true, "Fallback look"],
    ["blackout", { blackout: true }, "Blackout", true, "Blackout"],
    ["output", { output_enabled: false }, "DMX output off", true, "Output off"],
    ["preparing", { preparing_nodes: true }, "Preparing the DMX nodes", false, "Preparing nodes"],
    ["freeze", { frozen: true }, "Freeze", false, "Freeze"],
    ["grandmaster", { grand_master: 60 }, "Grand master", false, "Grand master 60%"],
  ] as const)(
    "derives %s with its text, sign and emergency flag",
    (id, patch, label, emergency, sign) => {
      const found = states(rig(patch)).find((item: { id: string }) => item.id === id);
      expect(found).toMatchObject({ kind: "state", emergency, sign });
      expect(found?.text).toContain(label);
      messages.setStates(states(rig(patch)));
      render();
      expect(text(document.querySelector('[role="region"][aria-label="Messages"]'))).toContain(
        label,
      );
    },
  );

  // @req US-899, FR-1616
  it("derives missing-node universes and gives the state its Universe settings action", () => {
    const fixtures = show().fixtures.map((fixture) => ({ ...fixture, universe: 3 }));
    const found = states(
      rig({ fixtures, universes: [{ universe: 3, route: null, values: [], set_channels: [1] }] }),
    ).find((item: { id: string }) => item.id === "unrouted");
    expect(found).toMatchObject({ emergency: false, action: { label: "Universe settings" } });
    expect(found?.text).toContain("3");
    messages.setStates(
      states(
        rig({ fixtures, universes: [{ universe: 3, route: null, values: [], set_channels: [1] }] }),
      ),
    );
    const bar = render();
    expect(button("Universe settings", bar)).toBeDefined();
  });

  // @req US-899, FR-1616
  it("offers Settings › Output and Settings › Master device on their state messages", () => {
    for (const [patch, label] of [
      [{ output_enabled: false }, "Settings › Output"],
      [{ preparing_nodes: true }, "Settings › Master device"],
    ] as const) {
      messages.reset();
      messages.setStates(states(rig(patch)));
      expect(messages.current?.action?.label).toBe(label);
    }
  });

  // @req US-899, FR-1616
  it("shows connection loss, fallback countdown, flash warning and refused effects", () => {
    const found = states(rig(), "outdated", 9);
    expect(found).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ emergency: true, text: expect.stringContaining("Connection") }),
        expect.objectContaining({
          emergency: true,
          text: expect.stringContaining("9"),
          sign: expect.stringContaining("9"),
        }),
      ]),
    );
    for (const item of found) {
      expect(item.sign.length).toBeGreaterThan(0);
      expect(item.emergency).toBe(true);
    }
    const effects = states(
      rig({
        flashing_effects: ["Strobe"],
        refused_effects: ["Chase: no fixture"],
      }),
    );
    expect(effects).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ text: expect.stringContaining("Strobe"), emergency: false }),
        expect.objectContaining({ text: expect.stringContaining("Chase"), emergency: false }),
      ]),
    );
    for (const item of effects) {
      expect(item.sign.length).toBeGreaterThan(0);
      expect(item.emergency).toBe(false);
    }
  });

  // @req US-899, FR-1616
  it("shows a state on opening, on growth, and removes both message and sign when it ends", () => {
    const first = states(rig({ blackout: true }));
    messages.setStates(first);
    expect(messages.current?.text).toContain("Blackout");
    messages.press();
    expect(messages.signs).toEqual(
      expect.arrayContaining([expect.objectContaining({ id: "blackout" })]),
    );
    messages.setStates(states(rig({ blackout: true, output_enabled: false })));
    expect(messages.current?.text).toContain("output");
    messages.setStates(states(rig()));
    expect(messages.signs).toHaveLength(0);
    expect(messages.current).toBeNull();
  });

  // @req US-899, FR-1616
  it("shows a growing list of unrouted universes again", () => {
    const fixtures = show().fixtures.map((fixture) => ({ ...fixture, universe: 3 }));
    const current = rig({
      fixtures,
      universes: [{ universe: 3, route: null, values: [], set_channels: [1] }],
    });
    messages.setStates(states(current));
    messages.press();
    messages.setStates(
      states(
        rig({
          fixtures: [...fixtures, { ...must(fixtures[0]), id: 99, universe: 4 }],
          universes: [
            ...current.universes,
            { universe: 4, route: null, values: [], set_channels: [1] },
          ],
        }),
      ),
    );
    expect(messages.current?.text).toMatch(/3.*4|4.*3/);
  });
});

describe("emergency priority and sign fitting", () => {
  // @req US-899, FR-1617
  it("places emergency signs before ordinary signs and names each one", () => {
    const bar = render();
    messages.setStates([
      state("freeze", "Freeze"),
      state("blackout", "Blackout", true),
      state("output", "Output off", true),
    ]);
    messages.confirm("Saved");
    flushSync();
    expect(messages.signs.map((item: { id: string }) => item.id)).toEqual([
      "blackout",
      "output",
      "freeze",
    ]);
    expect(button("Blackout", bar)).toBeDefined();
    expect(button("Output off", bar)).toBeDefined();
  });

  // divideBar({ width, history, action, signs: [{ emergency, width }], phone }) divides
  // the bar: `width` of the bar, `history` of "History", `action` of the action button (0
  // without one). It returns the signs shown, how many stand behind "+N", whether the
  // action button is shown at all (it may be shown shortened) and the width left for the
  // message. Padding, gaps and "+N" are its own.
  const sized = (id: string, width: number, emergency = false) => ({ id, width, emergency });
  const ids = (list: { id: string }[]) => list.map((item) => item.id);

  // @req US-899, FR-1613, FR-1617
  it("gives a wide bar to every sign, the action and the rest to the message", () => {
    const signs = [sized("blackout", 90, true), sized("freeze", 30), sized("unrouted", 30)];
    const divided = divideBar({ width: 1440, history: 70, action: 130, signs, phone: false });
    expect(ids(divided.shown)).toEqual(["blackout", "freeze", "unrouted"]);
    expect(divided).toMatchObject({ more: 0, action: true });
    expect(divided.message).toBeGreaterThan(1000);
    expect(divided.message).toBeLessThanOrEqual(1440 - 70 - 130 - 150);
  });

  // @req US-899, US-901, FR-1617, FR-1619
  it("folds ordinary signs first and keeps the message 45 % of the phone bar", () => {
    const signs = [
      sized("output", 78, true),
      sized("freeze", 34),
      sized("flashing", 34),
      sized("unrouted", 34),
    ];
    const divided = divideBar({ width: 390, history: 60, action: 130, signs, phone: true });
    expect(ids(divided.shown)).toContain("output");
    expect(divided.more).toBeGreaterThan(0);
    expect(divided.shown.length + divided.more).toBe(4);
    expect(divided.action).toBe(true);
    expect(divided.message).toBeGreaterThanOrEqual(0.45 * 390);
  });

  // @req US-901, FR-1619
  it("keeps the message at least 140 px on a phone bar of 300 px", () => {
    const divided = divideBar({ width: 300, history: 60, action: 120, signs: [], phone: true });
    expect(divided.message).toBeGreaterThanOrEqual(140);
  });

  // @req US-899, US-901, FR-1617, FR-1619
  it("drops the action before any emergency sign when 360 px are too narrow", () => {
    const signs = [
      sized("countdown", 85, true),
      sized("blackout", 75, true),
      sized("output", 80, true),
    ];
    const divided = divideBar({ width: 360, history: 60, action: 120, signs, phone: true });
    expect(ids(divided.shown)).toEqual(["countdown", "blackout", "output"]);
    expect(divided).toMatchObject({ more: 0, action: false, compact: true });
    // Room for the symbol and the beginning of the message.
    expect(divided.message).toBeGreaterThanOrEqual(24);
    expect(divided.message + 32 + 222).toBeLessThanOrEqual(360);
  });

  // @req US-899, FR-1617
  it("never folds an emergency sign into +N, however little room there is", () => {
    const signs = [sized("blackout", 100, true), sized("freeze", 50)];
    const divided = divideBar({ width: 120, history: 60, action: 0, signs, phone: true });
    expect(ids(divided.shown)).toEqual(["blackout"]);
    expect(divided.more).toBe(1);
  });

  // @req US-899, FR-1617
  it("opens History from the +N sign", () => {
    const widths = [78, 83, 28, 28, 28, 28, 28, 28];
    const bar = render("wide", { widths, width: 430, history: 60 });
    messages.setStates([
      state("blackout", "Blackout", true),
      state("output", "Output off", true),
      ...["freeze", "grandmaster", "preparing", "unrouted", "refused", "flashing"].map((id) =>
        state(id, id),
      ),
    ]);
    messages.confirm("Saved");
    flushSync();
    const more = must(bar.querySelector<HTMLButtonElement>('button[aria-label^="+"]'));
    more.click();
    flushSync();
    expect(document.querySelector('[role="dialog"][aria-label="History"]')).not.toBeNull();
  });
});

describe("history", () => {
  // @req US-900, FR-1618
  it("lists active states above earlier messages, newest first, with times", () => {
    messages.hint("First");
    vi.advanceTimersByTime(1000);
    messages.error("Second");
    // Pressed away: an unread error would keep the state from the bar.
    messages.press();
    vi.advanceTimersByTime(1000);
    messages.setStates([state("freeze", "Freeze")]);
    const bar = render();
    click("History", bar);
    const dialog = must(document.querySelector('[role="dialog"][aria-label="History"]'));
    expect(text(dialog)).toMatch(/Freeze[\s\S]*Second[\s\S]*First/);
    expect(dialog.querySelectorAll("time").length).toBeGreaterThanOrEqual(3);
    expect(button("History", bar).getAttribute("aria-expanded")).toBe("true");
  });

  // @req US-900, FR-1618
  it.each(["outside", "History", "Escape"])(
    "closes History by %s without a close button",
    (way) => {
      const bar = render();
      click("History", bar);
      const dialog = must(document.querySelector('[role="dialog"][aria-label="History"]'));
      expect(dialog.querySelector('button[aria-label="Close"]')).toBeNull();
      if (way === "outside") document.body.click();
      if (way === "History") click("History", bar);
      if (way === "Escape")
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      flushSync();
      expect(document.querySelector('[role="dialog"][aria-label="History"]')).toBeNull();
      expect(button("History", bar).getAttribute("aria-expanded")).toBe("false");
    },
  );

  // @req US-900, FR-1618
  it("moves an ended state into earlier messages with its original start time", () => {
    const began = Date.now();
    messages.setStates([state("freeze", "Freeze")]);
    vi.advanceTimersByTime(3000);
    messages.setStates([]);
    expect(messages.history.earlier).toEqual(
      expect.arrayContaining([expect.objectContaining({ text: "Freeze", at: began })]),
    );
    expect(messages.history.active).toHaveLength(0);
  });

  // @req US-900, FR-1618
  it("keeps only the newest 100 entries", () => {
    for (let i = 0; i < 101; i++) {
      messages.hint(`Message ${i}`);
      messages.press();
    }
    expect(messages.history.earlier).toHaveLength(100);
    expect(messages.history.earlier[0]?.text).toBe("Message 100");
    expect(messages.history.earlier.at(-1)?.text).toBe("Message 1");
  });

  /** The module as a page that is loaded again in the same tab gets it. */
  async function loadedAgain() {
    vi.resetModules();
    return (await import("../src/lib/messages.svelte")).messages;
  }

  // @req US-900, FR-1618
  it("restores the history with its times after the page is loaded again", async () => {
    const at = Date.now();
    messages.hint("Kept");
    messages.press();
    vi.advanceTimersByTime(5000);
    const fresh = await loadedAgain();
    expect(fresh).not.toBe(messages);
    expect(fresh.history.earlier).toEqual(
      expect.arrayContaining([expect.objectContaining({ text: "Kept", at })]),
    );
  });

  // @req US-900, FR-1618
  it("still lists an ended state with its start time after a reload", async () => {
    const began = Date.now();
    messages.setStates([state("freeze", "Freeze")]);
    vi.advanceTimersByTime(3000);
    messages.setStates([]);
    const fresh = await loadedAgain();
    expect(fresh.history.earlier).toEqual(
      expect.arrayContaining([expect.objectContaining({ text: "Freeze", at: began })]),
    );
  });

  // @req US-900, FR-1618
  it("starts with an empty history when the stored one is damaged", async () => {
    sessionStorage.setItem("dmx-messages", "{not json");
    const fresh = await loadedAgain();
    expect(fresh.history.earlier).toEqual([]);
    fresh.hint("After");
    expect(fresh.current?.text).toBe("After");
    fresh.press();
    expect(sessionStorage.getItem("dmx-messages")).toContain("After");
  });
});

describe("pressing in the bar", () => {
  // @req US-899, FR-1614
  it.each(["wide", "phone"] as const)("removes a message pressed on the %s layout", (layout) => {
    const bar = render(layout);
    messages.hint("Older");
    messages.error("Refused");
    flushSync();
    must(bar.querySelector<HTMLButtonElement>("button.message")).click();
    flushSync();
    expect(messages.current?.text).toBe("Older");
    if (layout === "phone") {
      expect(bar.hasAttribute("hidden")).toBe(true);
      expect(bar.querySelector("button.message")).toBeNull();
      return;
    }
    must(bar.querySelector<HTMLButtonElement>("button.message")).click();
    flushSync();
    expect(messages.current).toBeNull();
    expect(bar.querySelector("button.message")).toBeNull();
  });

  // @req US-899, FR-1613, FR-1614
  it("runs the action once and does not also count as a press on the message", () => {
    const bar = render();
    const run = vi.fn();
    messages.hint("Oldest");
    messages.hint("Older");
    messages.error("Universe 3 has no node", { label: "Universe settings", run });
    flushSync();
    click("Universe settings", bar);
    expect(run).toHaveBeenCalledOnce();
    // Whether the action also removes its own message is free; never a second one.
    expect(["Universe 3 has no node", "Older"]).toContain(messages.current?.text);
  });
});

describe("states over time", () => {
  const unroutedRig = (universes: number[]) => {
    const fixtures = universes.map((universe, i) => ({
      ...fixture(i + 1, `Par ${i + 1}`, ["Intensity"], 1),
      universe,
    }));
    return rig({
      fixtures,
      universes: universes.map((universe) => ({
        universe,
        route: null,
        values: [],
        set_channels: [1],
      })),
    });
  };

  // @req US-899, FR-1616
  it("takes the connection status, the seconds left and the node list", () => {
    // The signature of states(): show, connection status, seconds left or null, node list.
    const signature: (
      show: State,
      status?: Status,
      fallbackSeconds?: number | null,
      nodes?: NodeList,
    ) => ReturnType<typeof states> = states;
    expect(signature(rig(), "connecting", null)).toEqual([]);
    expect(signature(rig(), "connected", null)).toEqual([]);
    const routed = unroutedRig([3]);
    const route = {} as NonNullable<State["universes"][number]["route"]>;
    routed.universes = routed.universes.map((u) => ({ ...u, route }));
    expect(signature(routed, "connected", null)).toEqual([]);
    const nodes: NodeList = {
      nodes: [],
      ping_available: true,
      warnings: [{ universe: 3, warning: "NoReachableNode" }],
    };
    const [found] = signature(routed, "connected", null, nodes);
    expect(found).toMatchObject({ id: "unrouted", action: { label: "Universe settings" } });
  });

  // @req US-899, FR-1616
  it("does not show a state again when what it names shrinks", () => {
    messages.setStates(states(unroutedRig([3, 4])));
    messages.press();
    messages.setStates(states(unroutedRig([3])));
    expect(messages.current).toBeNull();
    expect(messages.signs).toEqual([expect.objectContaining({ id: "unrouted" })]);
    expect(messages.signs[0]?.text).not.toContain("4");
  });

  // @req US-899, FR-1616
  it("shows the flash warning again when one more effect flashes", () => {
    messages.setStates(states(rig({ flashing_effects: ["Strobe"] })));
    messages.press();
    messages.setStates(states(rig({ flashing_effects: ["Strobe", "Blinder"] })));
    expect(messages.current?.text).toContain("Blinder");
  });

  // @req US-899, FR-1616
  it("follows the grand master in its sign without showing the message at every step", () => {
    messages.setStates(states(rig({ grand_master: 60 })));
    messages.press();
    messages.setStates(states(rig({ grand_master: 50 })));
    expect(messages.current).toBeNull();
    expect(messages.signs).toEqual([expect.objectContaining({ sign: "Grand master 50%" })]);
  });

  // @req US-899, FR-1616, FR-1618
  it("counts down in the sign without a new message or history entry each second", () => {
    messages.setStates(states(rig(), "connected", 9));
    const entries = () => messages.history.active.length + messages.history.earlier.length;
    const before = entries();
    messages.press();
    for (const seconds of [8, 7, 6]) {
      vi.advanceTimersByTime(1000);
      messages.setStates(states(rig(), "connected", seconds));
    }
    expect(messages.current).toBeNull();
    expect(messages.signs[0]?.sign).toContain("6");
    expect(entries()).toBe(before);
  });
});

describe("priority of states and messages", () => {
  // @req US-899, FR-1617
  it("leaves a pressed emergency state as a sign when a later confirmation ends", () => {
    messages.setStates([state("blackout", "Blackout", true)]);
    messages.press();
    messages.confirm("State saved");
    vi.advanceTimersByTime(4000);
    expect(messages.current).toBeNull();
    expect(messages.signs).toEqual([expect.objectContaining({ id: "blackout" })]);
  });

  // @req US-899, FR-1617
  it.each(["confirm", "hint", "error"] as const)(
    "puts a beginning emergency state in the place of a %s at once",
    (kind) => {
      messages[kind]("Before");
      messages.setStates([state("blackout", "Blackout", true)]);
      expect(messages.current?.text).toBe("Blackout");
    },
  );

  /** The texts of the bar as the operator presses one message after the other. */
  const pressedAway = () => {
    const seen: string[] = [];
    for (let i = 0; i < 6 && messages.current; i++) {
      seen.push(messages.current.text);
      messages.press();
    }
    return seen;
  };
  const ids = () => messages.signs.map((s) => s.id);

  // @req US-899, FR-1614, FR-1616
  it("starts a new ordinary state as a sign while an error is shown, also after it", () => {
    messages.error("Change refused");
    messages.setStates([state("freeze", "Freeze")]);
    expect(messages.current?.text).toBe("Change refused");
    expect(ids()).toEqual(["freeze"]);
    expect(messages.history.active.map((m) => m.text)).toEqual(["Freeze"]);
    expect(pressedAway()).toEqual(["Change refused"]);
    expect(ids()).toEqual(["freeze"]);
  });

  // @req US-899, FR-1614, FR-1616
  it.each(["hint", "confirm"] as const)(
    "starts it as a sign while the error waits below a %s",
    (kind) => {
      messages.error("Change refused");
      messages[kind]("On top");
      messages.setStates([state("freeze", "Freeze")]);
      expect(pressedAway()).toEqual(["On top", "Change refused"]);
      expect(ids()).toEqual(["freeze"]);
    },
  );

  // @req US-899, FR-1616
  it("leaves a grown state a sign while an error is shown", () => {
    const grown = (...names: string[]) => [{ ...state("unrouted", names.join()), names }];
    messages.setStates(grown("3"));
    messages.press();
    messages.error("Change refused");
    messages.setStates(grown("3", "4"));
    expect(pressedAway()).toEqual(["Change refused"]);
    expect(ids()).toEqual(["unrouted"]);
  });

  // @req US-899, FR-1616, FR-1617
  it("keeps the error next behind an emergency when an ordinary state begins too", () => {
    messages.error("Change refused");
    messages.setStates([state("blackout", "Blackout", true)]);
    expect(messages.current?.text).toBe("Blackout");
    messages.setStates([state("blackout", "Blackout", true), state("freeze", "Freeze")]);
    expect(pressedAway()).toEqual(["Blackout", "Change refused"]);
    expect(ids()).toEqual(["blackout", "freeze"]);
  });

  // @req US-899, FR-1616
  it("shows the message of a sign pressed while an error is in the queue", () => {
    messages.error("Change refused");
    messages.setStates([state("freeze", "Freeze")]);
    messages.showState("freeze");
    expect(pressedAway()).toEqual(["Freeze", "Change refused"]);
  });

  // @req US-899, FR-1616
  it.each(["hint", "confirm"] as const)("still lets an ordinary state cover a %s", (kind) => {
    messages[kind]("Before");
    messages.setStates([state("freeze", "Freeze")]);
    expect(messages.current?.text).toBe("Freeze");
  });
});

describe("phone placement", () => {
  // @req US-901, FR-1619
  it("takes no room when idle", () => {
    const bar = render("phone");
    expect(bar.hasAttribute("hidden")).toBe(true);
  });

  // @req US-901, FR-1619
  it("shows an externally started Blackout above masters even while a sheet is open", () => {
    const bar = render("phone");
    messages.setStates([state("blackout", "Blackout", true)]);
    flushSync();
    expect(text(bar)).toContain("Blackout");
    expect(bar.hasAttribute("hidden")).toBe(false);
  });

  // @req US-901, FR-1619
  it("keeps routine messages in history without a row on the phone", () => {
    const bar = render("phone");
    messages.hint("A long message that needs two lines on a narrow phone");
    flushSync();
    expect(bar.className).toContain("phone");
    expect(bar.hasAttribute("hidden")).toBe(true);
    messages.openHistory();
    flushSync();
    expect(text(dialog())).toContain("A long message");
  });

  // @req US-911, FR-1636
  it("keeps Blackout and Freeze named beside a refused action on a narrow phone", () => {
    const bar = render("phone", { widths: [105, 95], width: 320, history: 60 });
    messages.setStates([state("blackout", "Blackout", true), state("freeze", "Freeze")]);
    messages.error("Command refused");
    flushSync();
    expect(text(bar.querySelector("button.message"))).toContain("Command refused");
    expect(text(button("Blackout", bar))).toContain("Blackout");
    expect(text(button("Freeze", bar))).toContain("Freeze");
  });
});

const region = () => must(document.querySelector('[role="region"][aria-label="Messages"]'));
const dialog = () => document.querySelector('[role="dialog"][aria-label="History"]');
const esc = () => {
  (document.activeElement ?? document.body).dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
  );
  flushSync();
};
const everywhere = () => [...messages.history.active, ...messages.history.earlier];

describe("repeated messages", () => {
  // @req US-900, FR-1618
  it("moves a repeated message to the top with its new time instead of adding one", () => {
    messages.hint("Left out: Wide");
    messages.press();
    vi.advanceTimersByTime(1000);
    messages.error("Other");
    messages.press();
    vi.advanceTimersByTime(1000);
    messages.hint("Left out: Wide");
    const again = Date.now();
    messages.press();
    expect(messages.history.earlier.map((m) => m.text)).toEqual(["Left out: Wide", "Other"]);
    expect(messages.history.earlier[0]?.at).toBe(again);
  });

  // @req US-900, FR-1618
  it("keeps the others and writes the storage once a second under refusals at frame rate", () => {
    messages.hint("Older");
    messages.press();
    messages.error("Refused");
    const writes = vi.spyOn(Storage.prototype, "setItem");
    for (let i = 0; i < 60; i++) {
      vi.advanceTimersByTime(16);
      messages.error("Refused");
    }
    expect(writes.mock.calls.length).toBeLessThanOrEqual(1);
    writes.mockRestore();
    messages.press();
    expect(everywhere().map((m) => m.text)).toEqual(["Refused", "Older"]);
  });
});

describe("announcing", () => {
  // @req US-899, FR-1616
  it.each([
    [
      "fallback countdown",
      /fallback look in/i,
      "8 s",
      (n: number) => states(rig(), "connected", n),
    ],
    ["grand master", /grand master/i, "8%", (n: number) => states(rig({ grand_master: n }))],
  ])("announces the %s once while its number changes", (_, words, later, at) => {
    render();
    messages.setStates(at(9));
    flushSync();
    const first = announced();
    expect(first).toMatch(words);
    // Once: neither twice in the text nor again as a label.
    expect(first).toBe(must(messages.current).text);
    messages.setStates(at(8));
    flushSync();
    expect(announced()).toBe(first);
    expect(text(region())).toContain(later);
  });

  // @req US-899, FR-1613, FR-1616
  it.each([
    ["an error", "alert", () => messages.error("Refused")],
    ["an emergency state", "alert", () => messages.setStates([state("blackout", "Dark", true)])],
    ["a hint", "status", () => messages.hint("Next")],
    ["a confirmation", "status", () => messages.confirm("Saved")],
    ["an ordinary state", "status", () => messages.setStates([state("freeze", "Held")])],
  ])("announces %s once, as %s, apart from its button", (_, role, raise) => {
    render();
    messages.hint("Older");
    flushSync();
    raise();
    flushSync();
    const present = must(messages.current).text;
    expect(announced(`[role="${role}"]`)).toBe(present);
    expect(announced()).toBe(present);
    const message = must(region().querySelector("button.message"));
    expect(message.closest(LIVE)).toBeNull();
    const live = [...document.querySelectorAll(`[role="${role}"]`)].find(
      (e) => text(e) === present,
    );
    expect(must(live).closest(".visually-hidden")).not.toBeNull();
  });
});

describe("colour and signs", () => {
  /** The colours that carry a meaning, each set to one that can be found again. */
  const MEANING = [
    "--danger-bg",
    "--danger",
    "--blackout-on",
    "--blackout",
    "--accent-bg",
    "--accent-bright",
    "--warn-bg",
    "--warn-text",
    "--ok",
    "--info",
  ];
  const sentinel = (i: number) => `rgb(${i + 1}, 2, 3)`;
  const meaning = MEANING.map((_, i) => sentinel(i));
  beforeEach(() =>
    MEANING.forEach((name, i) => document.documentElement.style.setProperty(name, sentinel(i))),
  );
  afterEach(() => document.documentElement.removeAttribute("style"));

  const symbolOf = (e: Element) => must(e.querySelector(".symbol"));
  const colourOf = (name: string) => sentinel(MEANING.indexOf(name));
  const plain = (e: Element, colour: string) => {
    for (const part of [e, ...e.querySelectorAll("*:not(.symbol)")]) {
      const style = getComputedStyle(part);
      expect(meaning).not.toContain(style.backgroundColor);
      expect(meaning).not.toContain(style.color);
    }
    expect(getComputedStyle(symbolOf(e)).color).toBe(colourOf(colour));
  };

  // @req US-899, FR-1613
  it.each([
    ["blackout", { blackout: true }, "--blackout"],
    ["output", { output_enabled: false }, "--danger"],
    ["freeze", { frozen: true }, "--accent-bright"],
    ["grandmaster", { grand_master: 60 }, "--warn-text"],
  ] as const)("colours only the symbol of the %s message and sign", (_, patch, colour) => {
    render();
    messages.setStates(states(rig(patch)));
    flushSync();
    plain(must(region().querySelector("button.message")), colour);
    messages.press();
    flushSync();
    plain(must(region().querySelector("button:has(.symbol)")), colour);
  });

  // @req US-899, FR-1613
  it("colours only the symbol of an error", () => {
    render();
    messages.error("Refused");
    flushSync();
    plain(must(region().querySelector("button.message")), "--danger");
  });

  // @req US-899, FR-1616, FR-1617
  it("shows ordinary signs as their symbol, emergency signs with their name", () => {
    render();
    messages.setStates(
      states(
        rig({ blackout: true, frozen: true, preparing_nodes: true, grand_master: 60 }),
        "connected",
        9,
      ),
    );
    messages.confirm("Saved");
    flushSync();
    const shown = (name: string) => {
      const sign = button(name, region());
      const symbol = text(symbolOf(sign));
      expect(symbol).not.toBe("");
      return text(sign).replace(symbol, "").trim();
    };
    expect(shown("Freeze")).toBe("");
    expect(shown("Preparing nodes")).toBe("");
    expect(shown("Grand master 60%")).toBe("60%");
    expect(text(button("Blackout", region()))).toContain("Blackout");
    expect(text(button("Fallback in 9 s", region()))).toContain("9 s");
  });

  // @req US-899, US-901, FR-1613, FR-1619
  it("shows an action together with signs and keeps its whole text as name and tooltip", () => {
    render("phone", { widths: [78, 28], width: 600, history: 60, action: 109 });
    messages.setStates([state("blackout", "Blackout", true), state("freeze", "Freeze")]);
    messages.error("Universe 3 has no node", { label: "Universe settings", run: () => {} });
    flushSync();
    const action = button("Universe settings", region());
    expect(action.getAttribute("title")).toBe("Universe settings");
    expect(action.getAttribute("aria-label")).toBe("Universe settings");
    expect(button("Blackout", region())).toBeDefined();
    expect(button("Freeze", region())).toBeDefined();
    expect(button("History", region())).toBeDefined();
  });
});

describe("keyboard and closing", () => {
  const focusIsUsable = () => {
    expect(document.activeElement?.isConnected).toBe(true);
    expect(document.activeElement?.closest("[hidden]")).toBeNull();
  };

  // @req US-900, FR-1618
  it("returns the focus to History when Escape closes the history", () => {
    render();
    button("History", region()).focus();
    click("History", region());
    esc();
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(button("History", region()));
  });

  // @req US-900, US-901, FR-1618, FR-1619
  it("does not leave the focus in the hidden bar of an idle phone", () => {
    render("phone");
    messages.openHistory();
    flushSync();
    esc();
    expect(dialog()).toBeNull();
    focusIsUsable();
  });

  // @req US-899, FR-1616
  it("keeps the focus in the bar when a sign is pressed by key", () => {
    render();
    messages.setStates([state("freeze", "Freeze")]);
    messages.press();
    flushSync();
    const sign = button("Freeze", region());
    sign.focus();
    click("Freeze", region());
    focusIsUsable();
    expect(region().contains(document.activeElement)).toBe(true);
  });

  // @req US-900, FR-1618
  it("closes the history by a press that the view below keeps to itself", () => {
    render();
    const view = document.body.appendChild(document.createElement("button"));
    view.addEventListener("click", (e) => e.stopPropagation());
    click("History", region());
    view.click();
    flushSync();
    expect(dialog()).toBeNull();
  });
});

describe("symbols in the history", () => {
  const symbolIn = (name: string) =>
    text(
      must([...must(dialog()).querySelectorAll("li")].find((li) => text(li).includes(name)))
        .firstElementChild,
    );

  // @req US-900, FR-1618
  it.each([
    ["Blackout", { blackout: true }],
    ["Freeze", { frozen: true }],
  ])("keeps the symbol of an ended %s, also after a reload", async (name, patch) => {
    const bar = render();
    messages.setStates(states(rig(patch)));
    click("History", bar);
    const symbol = symbolIn(name);
    messages.setStates([]);
    flushSync();
    expect(symbolIn(name)).toBe(symbol);
    await unmount(must(mounted));
    mounted = undefined;
    document.body.innerHTML = "";

    vi.resetModules();
    const svelte = await import("svelte");
    const Bar = (await import("../src/components/MessageBar.svelte")).default;
    const fresh = (await import("../src/lib/messages.svelte")).messages;
    const again = svelte.mount(Bar, { target: document.body, props: { layout: "wide" } });
    fresh.openHistory();
    svelte.flushSync();
    expect(symbolIn(name)).toBe(symbol);
    await svelte.unmount(again);
  });
});

describe("storage that throws", () => {
  // @req US-900, FR-1618
  it("keeps showing and listing messages", async () => {
    const full = () => {
      throw new Error("no storage");
    };
    const get = vi.spyOn(Storage.prototype, "getItem").mockImplementation(full);
    const set = vi.spyOn(Storage.prototype, "setItem").mockImplementation(full);
    vi.resetModules();
    const fresh = (await import("../src/lib/messages.svelte")).messages;
    fresh.hint("Still shown");
    expect(fresh.current?.text).toBe("Still shown");
    fresh.press();
    expect(fresh.history.earlier.map((m) => m.text)).toEqual(["Still shown"]);
    get.mockRestore();
    set.mockRestore();
  });
});

// @req US-911, FR-1636
it("keeps the text but retires the action of a withdrawn phone hint", () => {
  render("phone");
  const withdraw = messages.hint("Check the fixture", { label: "Open fixture", run: () => {} });
  withdraw();
  messages.hint("Check output", { label: "Open output", run: () => {} });
  messages.openHistory();
  flushSync();
  const history = must(dialog());
  expect(text(history)).toContain("Check the fixture");
  expect(text(history)).not.toContain("Open fixture");
  expect(button("Open output", history)).toBeTruthy();
});
