/// <reference types="vite/client" />
// One set of terms, capitals, numbers and delete questions in the UI (US-830).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ControlPages from "../src/ControlPages.svelte";
import Confirm from "../src/components/Confirm.svelte";
import Masters from "../src/Masters.svelte";
import Palettes from "../src/Palettes.svelte";
import { addressText, percentText } from "../src/lib/format";
import { channelLook } from "../src/lib/channelsboard";
import { addControl } from "../src/lib/controlpages";
import { FLOW_DESCRIPTION } from "../src/lib/flowboard";
import { paletteModes } from "../src/lib/palettes";
import { idleText } from "../src/lib/livecard";
import { messages, states } from "../src/lib/messages.svelte";
import type { Layout } from "../src/protocol/Layout";
import { button, click, must, text } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";
import { show } from "./fixtures/show";

const sources = import.meta.glob("../src/**/*.{svelte,ts}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** Every source line outside the generated protocol and the comments. */
const lines = Object.entries(sources)
  .filter(([file]) => !file.includes("/protocol/"))
  .flatMap(([file, code]) =>
    code
      .replace(/<!--[\s\S]*?-->|\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ""))
      .split(/\r?\n/)
      .map((line, i) => ({ at: `${file}:${i + 1}`, line: line.replace(/(^|\s)\/\/.*$/, "") })),
  );
const found = (pattern: RegExp) => lines.filter((l) => pattern.test(l.line)).map((l) => l.at);

let mounted: Record<string, unknown> | undefined;
beforeEach(() => window.localStorage.clear());
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

function render<P extends Record<string, unknown>>(component: Component<P>, initial: P) {
  mounted = mount(component, { target: document.body, props: liveProps(initial) });
  flushSync();
}

const layout: Layout = {
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [{ name: "A", controls: [] }],
};

describe("terms", () => {
  // @req US-830, FR-1470
  it("uses the word of the glossary", () => {
    expect(found(/Make instance|Make controls|Add to library|Live page editor/)).toEqual([]);
    expect(
      found(/Control pages|Group intensity|Connection matrix"|>\s*Connection matrix\s*$/),
    ).toEqual([]);
    expect(found(/Colour stripe in the knob|Raw channel|New own channel|"Session page"/)).toEqual(
      [],
    );
    expect(found(/Create a layout|Center out/)).toEqual([]);
  });

  // @req FR-1470
  it("uses row and Send terms in the merged Link panel", () => {
    const rows = sources["../src/components/LinkRows.svelte"];
    expect(rows).toContain('"No row: nothing of this target is driven."');
    expect(rows).toContain("aria-label={`Row of ${name}`}");
    expect(rows).toContain("aria-label={`Send for ${name}`}");
    expect(rows).toContain('title="Send amount"');
    expect(rows).not.toContain("aria-label={`Send amount of ${name}`}");
    expect(sources["../src/components/ControlProperties.svelte"]).toContain(
      "aria-label={`Send for ${targetName(t, show)}`}",
    );
    expect(sources["../src/components/ControlProperties.svelte"]).toContain(
      '"Choose knob stripe…"',
    );
    expect(sources["../src/components/ControlProperties.svelte"]).toContain(
      'aria-label="Link panel"',
    );
  });

  // @req US-830, FR-1470
  it("names a new control after its kind in the drawer", () => {
    const added = (kind: "ColourPicker" | "PositionPad" | "ColourMixer") =>
      addControl(layout, 0, kind, 1, 1).layout.pages[0]?.controls[0]?.name;
    expect(added("ColourPicker")).toBe("Colour picker 1");
    expect(added("PositionPad")).toBe("XY pad 1");
    expect(added("ColourMixer")).toBe("Colour mixer 1");
  });

  // @req US-830, FR-1471
  it("writes texts without a space before the ellipsis, dashes or an error prefix", () => {
    expect(
      found(/(choose|Choose|Loading|Connecting|reconnecting|copy|scene|output|controller) …/),
    ).toEqual([]);
    expect(found(/(—|[a-z] – [a-z])/)).toEqual([]);
    expect(found(/["'`>]Error:/)).toEqual([]);
    expect(found(/\bClick\b|double-click to|Each click/)).toEqual([]);
  });

  // @req US-830, FR-1472
  it("writes percentages, addresses and channels in one way", () => {
    expect(percentText(80)).toBe("80%");
    expect(percentText(79.6)).toBe("80%");
    expect(addressText(1, 5)).toBe("U1 · 5");
    expect(addressText(1, 5, 12)).toBe("U1 · 5–12");
    expect(found(/(\}|[0-9]) %(?![0-9a-zA-Z_])/)).toEqual([]);
    expect(found(/Fade \(ms\)/)).toEqual([]);
  });

  // @req US-830, FR-1473
  it("shows no instance, but definitions and effects", () => {
    expect(
      found(/\+ New effect["“<]|All instances|No effect instance|and their instances/),
    ).toEqual([]);
    expect(found(/["'`>][^"'`<>{}]*\b(No|an|this|effect) instance\b/)).toEqual([]);
    // "+ New definition" stands in the view bar, no longer in the tree (FR-1627).
    expect(found(/\+ New definition/)).not.toEqual([]);
    expect(sources["../src/effects/EffectsTree.svelte"]).toContain("All effects");
  });

  // @req US-830, FR-1474
  it("labels the intensity fader Intensity", () => {
    expect(channelLook("Intensity", null).label).toBe("Intensity");
  });

  // @req US-830, FR-1475
  it("calls the stored thing a project", () => {
    expect(found(/show menu|into the show|Copy into show|this show|every show|Shows keep/)).toEqual(
      [],
    );
  });

  // @req US-830, FR-1476
  it("says No target on a control without one", () => {
    expect(found(/Not linked|not linked|Saving not allowed/)).toEqual([]);
    expect(idleText("Fader")).toBe("No target");
    expect(idleText("Button")).toBe("No target or action");
  });

  // @req US-830, FR-1477
  it("offers the palette modes Use and Edit", () => {
    expect(paletteModes(false)).toEqual(["Use", "Edit"]);
    expect(paletteModes(true)).toEqual(["Use"]);
  });

  // @req US-830, FR-1478
  it("tells the mutes and solos apart by tooltip", () => {
    expect(found(/Mute: no light from this group \(programming stays\)/).length).toBeGreaterThan(0);
    expect(found(/Mute: no light from this fixture \(programming stays\)/).length).toBeGreaterThan(
      0,
    );
    expect(found(/Mute: take out of the output|Solo: only soloed (fixtures|groups give)/)).toEqual(
      [],
    );
  });

  // @req US-830, FR-1479
  it("describes Signal flow", () => {
    expect(FLOW_DESCRIPTION.fixture).toContain(
      "M on a fixture mutes its light, S solos it; M on a source row takes that source out of the mix.",
    );
    expect(FLOW_DESCRIPTION.control).toContain("a control, scene or effect is connected to");
  });

  // @req US-830, FR-1480
  it("drops the old mixing sentence of Connections", () => {
    expect(found(/higher value wins for intensity|FR-1037\)\./)).toEqual([]);
  });

  // @req US-830, FR-1481, FR-1616
  it("points to Universe settings", () => {
    expect(found(/Output settings/)).toEqual([]);
    expect(sources["../src/screens/setup/AddressView.svelte"]).toContain("Universe settings");
    // The notice of the message bar offers it too and opens the same place.
    const fixtures = show().fixtures.map((f) => ({ ...f, universe: 3 }));
    const notice = states(
      show({ fixtures, universes: [{ universe: 3, route: null, values: [], set_channels: [1] }] }),
    ).find((s) => s.id === "unrouted");
    expect(notice?.action?.label).toBe("Universe settings");
    const navigate = vi.fn();
    messages.navigate = navigate;
    notice?.action?.run();
    messages.reset();
    expect(navigate.mock.calls).toEqual([["Settings", "Universes"]]);
    // The button opens Settings › Universes, not Settings › Output.
    const setup = sources["../src/screens/SetupScreen.svelte"] ?? "";
    expect(setup).toContain('ctx.open("Settings", "Universes")');
    expect(setup).not.toContain('ctx.open("Settings", "Output")');
    expect(sources["../src/screens/SettingsScreen.svelte"]).toContain(
      'ctx.section === "Universes"',
    );
  });
});

describe("delete asks in the page", () => {
  // @req US-830, FR-1485
  it("asks before it deletes a layout, naming it", () => {
    const sent: unknown[] = [];
    render(ControlPages as unknown as Component<Record<string, unknown>>, {
      show: show({ layouts: [layout] }),
      selection: [],
      send: (m: unknown) => sent.push(m),
    });
    vi.useFakeTimers();
    must(document.querySelector('[aria-label="Hold to edit this page"]')).dispatchEvent(
      new MouseEvent("pointerdown", { bubbles: true }),
    );
    vi.advanceTimersByTime(700);
    flushSync();
    vi.useRealTimers();
    click("Delete layout");
    expect(sent).toEqual([]);
    const asked = must(document.querySelector('[role="alertdialog"]'));
    expect(text(asked)).toContain("Desk");
    expect(button("Delete layout", asked).className).toContain("solid");
    button("Delete layout", asked).click();
    flushSync();
    expect(sent).toContainEqual({ type: "DeleteLayout", name: "Desk" });
  });

  // @req US-830, FR-1485
  it("asks in no browser dialog", () => {
    expect(found(/window\.(confirm|prompt)|(^|[^.\w])(confirm|prompt)\(`/)).toEqual([]);
  });
});

describe("palette delete and grand master", () => {
  // @req US-830, FR-1485
  it("asks in the page before it deletes a palette that nothing uses", () => {
    const sent: unknown[] = [];
    render(Palettes as unknown as Component<Record<string, unknown>>, {
      show: show({ palettes: [{ name: "Festival", colours: [] }] }),
      selection: [],
      send: (m: unknown) => sent.push(m),
    });
    click("Edit");
    click("Delete");
    const asked = must(document.querySelector('[role="alertdialog"][aria-modal="true"]'));
    expect(text(asked)).toContain("Delete the palette “Festival”?");
    expect(sent).toEqual([]);
    click("Delete palette", asked);
    expect(sent).toEqual([{ type: "DeletePalette", name: "Festival", confirmed: false }]);
  });

  // @req US-830, FR-1470
  it.each(["top", "right"] as const)("writes Grand master in the %s masters", (place) => {
    render(Masters as unknown as Component<Record<string, unknown>>, {
      show: show({}),
      send: () => {},
      place,
    });
    expect(text(must(document.querySelector(".master .gm")))).toMatch(/^Grand master/);
    expect(document.body.textContent).not.toMatch(/\bGM\b/);
  });

  // @req US-830, FR-1470
  it("reads GM of the phone masters bar as Grand master", () => {
    render(Masters as unknown as Component<Record<string, unknown>>, {
      show: show({}),
      send: () => {},
      place: "bar",
    });
    const gm = must(document.querySelector(".master .gm"));
    expect(text(must(gm.querySelector('[aria-hidden="true"]')))).toBe("GM");
    expect(text(must(gm.querySelector(".visually-hidden")))).toBe("Grand master");
  });

  // @req US-830, FR-1475
  it("says project where a text means the stored thing", () => {
    expect(found(/Filled from the show|the show as its/)).toEqual([]);
  });
});

describe("the question box", () => {
  const open = () => {
    const closed = vi.fn();
    render(Confirm as unknown as Component<Record<string, unknown>>, {
      question: "Delete the scene “Night”?",
      action: "Delete",
      danger: true,
      onyes: () => {},
      onno: closed,
    });
    return closed;
  };
  const press = (target: Element, key: string, shiftKey = false) => {
    const event = new KeyboardEvent("keydown", { key, shiftKey, bubbles: true, cancelable: true });
    target.dispatchEvent(event);
    flushSync();
    return event;
  };

  // @req US-830, FR-1485
  it("is named by its question", () => {
    open();
    const box = must(document.querySelector('[role="alertdialog"]'));
    const id = must(box.getAttribute("aria-labelledby"));
    expect(text(document.getElementById(id))).toBe("Delete the scene “Night”?");
  });

  // @req US-830, FR-1485
  it("closes alone on Escape", () => {
    const behind = vi.fn();
    window.addEventListener("keydown", behind);
    const closed = open();
    press(button("Cancel"), "Escape");
    window.removeEventListener("keydown", behind);
    expect(closed).toHaveBeenCalledOnce();
    expect(behind).not.toHaveBeenCalled();
  });

  // @req US-830, FR-1485
  it("keeps the focus inside", () => {
    open();
    const [cancel, yes] = [button("Cancel"), button("Delete")];
    yes.focus();
    expect(press(yes, "Tab").defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(cancel);
    expect(press(cancel, "Tab", true).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(yes);
  });
});
