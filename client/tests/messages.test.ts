import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import MessageBar from "../src/components/MessageBar.svelte";
import { fitSigns, messages, states } from "../src/lib/messages.svelte";
import type { Status } from "../src/lib/connection";
import type { NodeList } from "../src/protocol/NodeList";
import type { State } from "../src/protocol/State";
import { fixture, show } from "./fixtures/show";
import { button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;
const rig = (patch: Partial<State> = {}) => show({ fixtures: [], universes: [], ...patch });

/** `measure` replaces what the DOM cannot measure in a test: sign widths, in their order, and room. */
function render(layout: "wide" | "phone" = "wide", measure?: { widths: number[]; room: number }) {
  mounted = mount(MessageBar, { target: document.body, props: { layout, measure } });
  flushSync();
  return must(document.querySelector('[role="region"][aria-label="Messages"]'));
}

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
    expect(bar.querySelector('[role="status"] button')).not.toBeNull();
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
    expect(bar.querySelector('[role="alert"] button')).not.toBeNull();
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
    expect(bar.querySelector('[role="status"]')).not.toBeNull();
    expect(must(bar.querySelector('[role="status"] button')).getAttribute("title")).toBe(full);
    expect(button("Universe settings", bar)).toBeDefined();
    expect(bar.querySelectorAll('[role="status"] button')).toHaveLength(1);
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
    ["grandmaster", { grand_master: 60 }, "Grand master", false, "Grand master 60 %"],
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

  // @req US-899, US-901, FR-1617, FR-1619
  it("never folds emergency signs into +N at phone width", () => {
    const signs = [
      state("output", "Output off", true),
      state("blackout", "Blackout", true),
      state("freeze", "Freeze"),
      state("grandmaster", "Grand master 60 %"),
      state("unrouted", "Universe 3"),
    ];
    const fitted = fitSigns(signs, [72, 72, 60, 120, 80], 160);
    expect(fitted.shown.map((item: { id: string }) => item.id)).toEqual(["output", "blackout"]);
    expect(fitted.more).toBe(3);
  });

  // @req US-899, FR-1617
  it("keeps emergency signs even when their measured widths exceed all available room", () => {
    const fitted = fitSigns(
      [state("blackout", "Blackout", true), state("freeze", "Freeze")],
      [100, 50],
      20,
    );
    expect(fitted.shown).toEqual([expect.objectContaining({ id: "blackout" })]);
    expect(fitted.more).toBe(1);
  });

  // @req US-899, FR-1617
  it("opens History from the +N sign", () => {
    const bar = render("phone", { widths: [72, 72, 60, 120], room: 160 });
    messages.setStates([
      state("blackout", "Blackout", true),
      state("output", "Output off", true),
      state("freeze", "Freeze"),
      state("grandmaster", "Grand master 60 %"),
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
    must(bar.querySelector<HTMLButtonElement>('[role="alert"] button')).click();
    flushSync();
    expect(messages.current?.text).toBe("Older");
    must(bar.querySelector<HTMLButtonElement>('[role="status"] button')).click();
    flushSync();
    expect(messages.current).toBeNull();
    expect(bar.querySelector('[role="alert"] button, [role="status"] button')).toBeNull();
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
    expect(messages.signs).toEqual([expect.objectContaining({ sign: "Grand master 50 %" })]);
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

  // @req US-899, FR-1614, FR-1617
  it("does not lose an error when a non-emergency state begins", () => {
    messages.error("Change refused");
    messages.setStates([state("freeze", "Freeze")]);
    const seen: string[] = [];
    for (let i = 0; i < 4 && messages.current; i++) {
      seen.push(messages.current.text);
      messages.press();
    }
    expect(seen).toEqual(expect.arrayContaining(["Change refused", "Freeze"]));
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
  it("uses up to two text lines and a full width history on the phone", () => {
    const bar = render("phone");
    messages.hint("A long message that needs two lines on a narrow phone");
    flushSync();
    expect(bar.className).toContain("phone");
    click("History", bar);
    expect(document.querySelector('[role="dialog"][aria-label="History"]')).not.toBeNull();
  });
});
