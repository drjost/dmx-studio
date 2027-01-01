// @vitest-environment node
// The effects screen as it is drawn: rows, side list and running effects
// (US-629, US-631).
import { describe, expect, it } from "vitest";
import { render } from "svelte/server";
import EffectsScreen from "../src/screens/EffectsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import type { State } from "../src/protocol/State";
import { make, state } from "./fixtures/effectscreen";

describe("the effects screen", () => {
  const running = make({ inputs: { Speed: { from: "Control", control: "Speed" } } });
  const still = make({ name: "Still", definition: "Flat", targets: [], order: [] });
  const page = (patch: Partial<State> = {}) =>
    render(EffectsScreen, {
      props: {
        ctx: {
          show: state([running, still], { running_effects: ["Wash chase"], ...patch }),
          send: () => {},
          connected: false,
          panels: "side",
          section: undefined,
        } as unknown as ScreenContext,
      },
    }).body;
  /** The markup of one row of the list. */
  const row = (html: string, name: string) =>
    html.split("<article").find((part) => part.includes(`aria-label="${name}"`)) ?? "";

  // @req FR-981, US-629
  it("shows one row per instance: inputs, then start, name, type and Direction, then matrix", () => {
    const html = row(page(), "Wash chase");
    const places = ['class="ins', 'class="mid', 'class="outputs'].map((c) => html.indexOf(c));
    expect(places.every((p) => p >= 0)).toBe(true);
    expect([...places].sort((a, b) => a - b)).toEqual(places);
    const order = ["Stop Wash chase", "Wash chase", "Chase", "Direction"].map((t) =>
      html.indexOf(t, places[1]),
    );
    expect([...order].sort((a, b) => a - b)).toEqual(order);
    expect(row(page(), "Still")).toContain("Start Still");
    expect(row(page(), "Still")).not.toContain("Direction");
  });

  // @req FR-983, FR-982
  it("shows live values only as the level bars of the inputs", () => {
    const html = row(page({ control_levels: [{ control: "Speed", level: 50 }] }), "Wash chase");
    const [inputs, matrixPart] = html.split('class="outputs');
    expect(inputs).toContain("width: 50%");
    expect(matrixPart).not.toContain("width: 50%");
  });

  // @req FR-987, US-629
  it("has the groups and fixtures beside the list", () => {
    const html = page();
    expect(html).toContain('aria-label="Groups and fixtures"');
    expect(html).toContain("PAR 3");
  });

  // @req FR-986, FR-991, FR-1627, US-631, US-906
  it("offers + Effect, and lists the running instances with targets and Stop all", () => {
    const html = page();
    expect(html).toContain("+ Effect");
    expect(html).toContain("Stop all effects");
    // The tree is the list of the running effects.
    expect(html).not.toContain('aria-label="Running effects"');
    const list = html.slice(html.indexOf('aria-label="Definitions and effects"'));
    expect(list).toContain('aria-label="Stop Wash chase (tree)"');
    expect(list).toContain('title="Wash, PAR 1"');
  });
});

describe("the effect inputs fed by a labelled control", () => {
  const running = make({
    inputs: {
      Speed: { from: "Control", control: "Speed" },
      On: { from: "Control", control: "Flash" },
    },
  });
  /** The names of the input lines, with these Live labels on a fader and a button. */
  function inputs(speed: string, flash: string) {
    const controls = [
      { name: "Speed", label: speed, kind: "Fader", x: 1, y: 1, w: 1, h: 1 },
      { name: "Flash", label: flash, kind: "Button", x: 2, y: 1, w: 1, h: 1 },
    ];
    const layouts = [{ name: "Live", columns: 8, rows: 6, pages: [{ name: "A", controls }] }];
    const html = render(EffectsScreen, {
      props: {
        ctx: {
          show: state([running], { layouts } as unknown as Partial<State>),
          send: () => {},
          connected: false,
          panels: "side",
          section: undefined,
        } as unknown as ScreenContext,
      },
    }).body;
    return [...html.matchAll(/aria-label="Input ([^"]*)"/g)].map((m) => m[1]);
  }

  // @req FR-982, FR-396
  it("names the fader and the button by their Live labels after the kind word", () => {
    expect(inputs("Chase speed", "Go now")).toEqual(
      expect.arrayContaining(["Speed: Fader Chase speed", "On: Button Go now"]),
    );
  });

  // @req FR-982, FR-396
  it("names them by their internal names where the label is blank", () => {
    expect(inputs("   ", "")).toEqual(
      expect.arrayContaining(["Speed: Fader Speed", "On: Button Flash"]),
    );
  });
});
