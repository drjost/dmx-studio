// The unified Live control cards (US-810 to US-814, FR-1430 to FR-1469,
// ADR-0151, ADR-0152).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import LiveControl from "../src/components/LiveControl.svelte";
import ControlProperties from "../src/components/ControlProperties.svelte";
import PhoneControl from "../src/phone/PhoneControl.svelte";
import cardRaw from "../src/components/LiveCard.svelte?raw";
import liveRaw from "../src/components/LiveControl.svelte?raw";
import { buttonLook, contrastInk, offFill, SYMBOLS } from "../src/lib/buttonlook";
import { pressMessages, releaseMessages, rowPressMessages } from "../src/lib/controls";
import { phoneGrid } from "../src/lib/controlpages";
import { knobStripe } from "../src/lib/knobstripe";
import {
  buttonWord,
  canMute,
  description,
  fitValue,
  hasMute,
  mixerValue,
  percentValue,
  pickerValue,
  shownParts,
  subText,
  xyValue,
} from "../src/lib/livecard";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { Link } from "../src/protocol/Link";
import type { State } from "../src/protocol/State";
import type { ValuesReport } from "../src/protocol/ValuesReport";
import { all, must, text } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, show } from "./fixtures/show";

const pars: Link = { type: "Group", name: "Pars" };

function control(kind: Control["kind"], extra: Partial<Control> = {}): Control {
  return { name: "C", kind, x: 1, y: 1, w: 1, h: 1, ...extra };
}

const attributeRow = (attribute: "Intensity" | "Red" | "Green") => ({
  target: pars,
  drive: { to: "Attribute" as const, attribute },
});

const fader = (extra: Partial<Control> = {}) =>
  control("Fader", { label: "Front", rows: [attributeRow("Intensity")], ...extra });

const button = (extra: Partial<Control> = {}) =>
  control("Button", {
    label: "Chase",
    press: [{ type: "StartEffect", name: "Strobe" }],
    release: [{ type: "StopEffect", name: "Strobe" }],
    latch: true,
    ...extra,
  });

// jsdom has none; the colour grid measures its cells with it.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

let mounted: ReturnType<typeof mount> | undefined;
const sent: ClientMessage[] = [];
const send = (m: ClientMessage) => void sent.push(m);

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  sent.length = 0;
  document.body.innerHTML = "";
});

function card(c: Control, state: State = show(), component: typeof LiveControl = LiveControl) {
  mounted = mount(component, {
    target: document.body,
    props: { control: c, show: state, selection: [], send },
  });
  flushSync();
  return must(document.querySelector<HTMLElement>(".live"));
}

const title = () => text(document.querySelector(".cardtitle"));
const desc = () => text(document.querySelector(".desc"));
const value = () => text(document.querySelector(".val"));
const muteButton = () => document.querySelector<HTMLButtonElement>("button.mute");

describe("one card for every kind", () => {
  // @req US-810, FR-1430, FR-1431, FR-1432
  it.each([
    "Fader",
    "Knob",
    "Button",
    "PositionPad",
    "ColourPicker",
    "ColourMixer",
    "ColourGrid",
    "ColourRow",
    "Crossfader",
    "Positions",
    "GoboWheel",
    "SceneList",
  ] as const)("gives a %s its title, its M and its bottom row", (kind) => {
    card(control(kind, { label: "Title" }));
    expect(title()).toBe("Title");
    expect(muteButton()).not.toBeNull();
    expect(document.querySelector(".cardbody")).not.toBeNull();
    expect(document.querySelector(".cardfoot")).not.toBeNull();
  });

  // @req FR-1431
  it("cuts the title on one line", () => {
    expect(cardRaw).toMatch(/\.cardtitle \{[^}]*text-overflow: ellipsis;/);
    expect(cardRaw).toMatch(/\.cardtitle \{[^}]*white-space: nowrap;/);
  });

  // @req FR-1432
  it("has no M on the preview in edit mode", () => {
    mounted = mount(LiveControl, {
      target: document.body,
      props: { control: button(), show: show(), selection: [], send, editing: true },
    });
    flushSync();
    expect(muteButton()).toBeNull();
  });

  // @req US-810, FR-1436
  it("shows a label with its title only", () => {
    card(control("Label", { label: "Demo" }));
    expect(title()).toBe("Demo");
    expect(muteButton()).toBeNull();
    expect(document.querySelector(".cardfoot")).toBeNull();
  });

  // @req US-810, FR-1435, FR-1432
  it("shows a display with its readout and only its description below, without M", () => {
    card(control("LevelMeter"));
    expect(muteButton()).toBeNull();
    expect(document.querySelector(".cardbody .display")).not.toBeNull();
    expect(desc()).toBe("Level meter");
    expect(document.querySelector(".val")).toBeNull();
  });

  // @req FR-1459, US-810
  it("shows the same card on the phone", () => {
    card(fader(), show(), PhoneControl as unknown as typeof LiveControl);
    expect(title()).toBe("Front");
    expect(muteButton()).not.toBeNull();
    expect(desc()).toBe("Intensity");
    expect(value()).toMatch(/^\d+%$/);
  });

  // @req FR-1461
  it("lets the body give way first and clips what does not fit", () => {
    expect(cardRaw).toMatch(/\.cardbody \{[^}]*min-height: 0;/);
    expect(cardRaw).toMatch(/\.cardbody \{[^}]*overflow: hidden;/);
    expect(cardRaw).toMatch(/\.live \{[^}]*overflow: hidden;/);
  });
});

describe("the value", () => {
  // @req US-810, FR-1441, FR-1442
  it("is the position in whole percent without the attribute", () => {
    expect(percentValue(72.4)).toEqual({ full: "72%", short: "72" });
    expect(percentValue(120).full).toBe("120%");
  });

  // @req FR-1443
  it("names both axes of an XY pad", () => {
    const xy = control("PositionPad");
    expect(xyValue(xy, 40, 62)).toEqual({ full: "Pan 40% · Tilt 62%", short: "P 40 · T 62" });
  });

  // @req US-813, FR-1444
  it("says hue, saturation and the parts of a colour picker", () => {
    const v = pickerValue(
      { hue: 210, saturation: 80 },
      { White: 102, Amber: 0, UV: 0 },
      ["Red", "Green", "Blue", "Amber", "White", "UV"],
      "#55aaff",
    );
    expect(v?.full).toBe("H 210° S 80 · W 40 A 0 UV 0");
    expect(v?.short).toBe("H 210 S 80");
    expect(v?.swatch).toBe("#55aaff");
  });

  // @req US-813, FR-1445
  it("lists every shown part of a colour mixer with its letter", () => {
    const v = mixerValue({ Red: 255, Green: 96, Amber: 30, White: 40 }, [
      "Red",
      "Green",
      "Blue",
      "Amber",
      "White",
      "UV",
    ]);
    expect(v.full).toBe("R 100 G 38 B 0 A 12 W 16 UV 0");
    expect(v.short).toBe("100 38 0 12 16 0");
  });

  // @req US-810, FR-1433, FR-1434
  it("takes the short form where the full one does not fit, then the whole row", () => {
    const v = { full: "Pan 40% · Tilt 62%", short: "P 40 · T 62" };
    expect(fitValue(v, 200, 120, 80)).toEqual({ text: v.full, alone: false });
    expect(fitValue(v, 100, 120, 80)).toEqual({ text: v.short, alone: false });
    expect(fitValue(v, 60, 120, 80)).toEqual({ text: v.short, alone: true });
    // Not measured yet, as before the first layout.
    expect(fitValue(v, 0, 0, 0)).toEqual({ text: v.full, alone: false });
  });

  // @req US-810, FR-1433
  it("never cuts the value and cuts the description with an ellipsis", () => {
    expect(cardRaw).toMatch(/\.desc \{[^}]*text-overflow: ellipsis;/);
    expect(cardRaw).toMatch(/\.val \{[^}]*flex: none;/);
    expect(cardRaw).not.toMatch(/\.val \{[^}]*text-overflow/);
  });

  // @req US-810, FR-1451
  it("says Held, Current, On or Off for a button, and nothing without an on state", () => {
    const s = show();
    expect(buttonWord(button(), s, false)).toBe("Off");
    const running = show({
      running_effects: ["Strobe"],
      effects: { instances: [{ name: "Strobe", definition: "D" }], definitions: [] },
    } as unknown as Partial<State>);
    expect(buttonWord(button(), running, false)).toBe("On");
    const scene = control("Button", { press: [{ type: "RecallScene", name: "Intro" }] });
    expect(buttonWord(scene, s, false)).toBe("Off");
    expect(buttonWord(scene, show({ current_scene: "Intro" }), false)).toBe("Current");
    const flash = control("Button", {
      press: [{ type: "FlashFixtures", fixtures: [1] }],
    });
    expect(buttonWord(flash, s, true)).toBe("Held");
    expect(buttonWord(flash, s, false)).toBe("Off");
    expect(buttonWord(control("Button", { press: [{ type: "TapTempo" }] }), s, false)).toBe("");
  });

  // @req FR-1449
  it("shows the colour pressed last on this device for a row, and none before", () => {
    const row = control("ColourRow", {
      targets: [pars],
      colours: [{ name: "Deep blue", colour: { red: 0, green: 0, blue: 60 } }],
    });
    card(row);
    expect(value()).toBe("");
    must(document.querySelector<HTMLButtonElement>('[aria-label="Deep blue"]')).click();
    flushSync();
    expect(value()).toBe("Deep blue");
    expect(document.querySelector(".val .swatchmark")).not.toBeNull();
  });

  // @req FR-1449
  it("shows the colour pressed last on a colour grid", () => {
    card(control("ColourGrid", { targets: [pars] }));
    expect(value()).toBe("");
    must(document.querySelector<HTMLButtonElement>('[aria-label="amber"]')).click();
    flushSync();
    expect(value()).toBe("amber");
  });

  // @req FR-1450
  it("shows the preset, the gobo or the current scene chosen", () => {
    card(control("SceneList"), show({ current_scene: "Chorus" }));
    expect(value()).toBe("Chorus");
    void unmount(mounted as NonNullable<typeof mounted>);
    mounted = undefined;
    document.body.innerHTML = "";
    card(
      control("Positions", {
        targets: [{ type: "Group", name: "Spots" }],
        presets: [{ name: "Stage", positions: [] }],
      }),
    );
    expect(value()).toBe("");
    must(document.querySelector<HTMLButtonElement>(".preset")).click();
    flushSync();
    expect(value()).toBe("Stage");
  });
});

describe("the description", () => {
  // @req US-811, FR-1437
  it("is the text of the operator, upright, on every kind but a label", () => {
    card(fader({ caption: "Audience blinders" }));
    expect(desc()).toBe("Audience blinders");
    expect(document.querySelector(".desc.default")).toBeNull();
  });

  // @req US-811, FR-1438
  it("defaults a fader to what its first row drives, in grey italics", () => {
    const s = show({
      group_channels: [
        { group: "Pars", channels: [{ name: "Intensity", kind: "Attribute", routes: [] }] },
      ] as unknown as NonNullable<State["group_channels"]>,
    });
    expect(description(fader(), s)).toEqual({ text: "Intensity", own: false });
    const grouped = fader({
      rows: [
        {
          target: { type: "GroupChannel", group: "Pars", channel: "Intensity" },
          drive: { to: "Value" },
        },
      ],
    });
    expect(description(grouped, s).text).toBe("Pars · Intensity");
    expect(description(fader({ rows: [attributeRow("Red"), attributeRow("Green")] }), s).text).toBe(
      "Red +1",
    );
    const effect = control("Knob", {
      rows: [{ target: { type: "Effect", name: "Glow" }, drive: { to: "Speed" } }],
    });
    expect(description(effect, s).text).toBe("Glow · Speed");
    expect(description(control("Fader"), s).text).toBe("");
    card(fader());
    expect(document.querySelector(".desc.default")).not.toBeNull();
    expect(cardRaw).toMatch(/\.desc\.default \{[^}]*font-style: italic;/);
  });

  // @req US-811, FR-1439
  it("has a default for every other kind", () => {
    const s = show();
    const of = (kind: Control["kind"], extra: Partial<Control> = {}) =>
      description(control(kind, extra), s).text;
    expect(of("PositionPad")).toBe("Pan / Tilt");
    expect(of("ColourPicker")).toBe("Colour");
    expect(of("ColourGrid")).toBe("Colour");
    expect(of("ColourMixer")).toBe("Red");
    expect(of("ColourRow")).toBe("Master palette");
    expect(of("ColourRow", { targets: [{ type: "Palette", palette: "Brand" }] })).toBe("Brand");
    expect(of("Crossfader")).toBe("Scenes");
    expect(of("SceneList")).toBe("Scenes");
    expect(of("Positions")).toBe("Position");
    expect(of("GoboWheel")).toBe("Gobo");
    expect(of("LevelMeter")).toBe("Level meter");
    expect(of("Button", { press: [{ type: "RecallScene", name: "Intro" }] })).toBe("0 parts · 0 s");
    expect(of("Button", { press: [{ type: "TapTempo" }] })).toBe("Tap tempo");
  });

  // @req US-811, FR-1440
  it("edits the description right below the label, with the default as placeholder", () => {
    const layout = {
      name: "Desk",
      columns: 8,
      rows: 6,
      pages: [{ name: "Main", controls: [fader()] }],
    };
    const edits: (typeof layout)[] = [];
    mounted = mount(ControlProperties, {
      target: document.body,
      props: liveProps({
        layout,
        page: 0,
        index: 0,
        show: show({ layouts: [layout] }),
        selection: [],
        send,
        onedit: (e: { layout: typeof layout }) => edits.push(e.layout),
        oncopy: () => undefined,
        onclose: () => undefined,
      }),
    });
    flushSync();
    const fields = all(".side-body > label.field").map((l) => text(l));
    expect(fields.slice(0, 2)).toEqual(["Label", "Description"]);
    const input = must(document.querySelector<HTMLInputElement>('[aria-label="Description"]'));
    expect(input.placeholder).toBe("Intensity");
    input.value = "Audience blinders";
    input.dispatchEvent(new Event("change", { bubbles: true }));
    expect(edits.at(-1)?.pages[0]?.controls[0]?.caption).toBe("Audience blinders");
    input.value = " ";
    input.dispatchEvent(new Event("change", { bubbles: true }));
    expect(edits.at(-1)?.pages[0]?.controls[0]?.caption).toBeUndefined();
  });

  // @req US-810, FR-1469
  it("says the output of a Channel value fader while another source wins", () => {
    const target: Link = { type: "Channel", universe: 1, channel: 1 };
    const c = control("Fader", {
      behaviour: "ChannelValue",
      targets: [target],
      caption: "Desk lamp",
    });
    const s = show({
      channel_values: [{ target, level: 72, output: 61 }],
    } as unknown as Partial<State>);
    card(c, s);
    expect(desc()).toBe("out 61%");
    expect(value()).toBe("72%");
  });
});

describe("mute", () => {
  // @req US-810, FR-1432
  it("has an M on every kind but displays and labels", () => {
    expect(hasMute(control("Fader"))).toBe(true);
    expect(hasMute(control("Label"))).toBe(false);
    expect(hasMute(control("Status"))).toBe(false);
  });

  // @req US-810, FR-1432, FR-1591
  it("greys the M out where mute is not built yet", () => {
    card(fader({ rows: [] }));
    const m = must(muteButton());
    expect(m.disabled).toBe(true);
    expect(m.title).toBe("Mute is not available for this control yet");
    // Some browsers show no tooltip on a disabled button: its wrapper has it.
    expect(m.parentElement?.title).toBe(m.title);
  });

  // @req US-830, FR-1478
  it("tells a source mute apart by its tooltip", () => {
    card(fader());
    expect(must(muteButton()).title).toBe("Mute this source: it leaves the mix");
  });

  // @req US-830, FR-1478
  it("says how to unmute a muted source", () => {
    card(fader({ muted: true }));
    expect(must(muteButton()).title).toBe("Muted: press to unmute");
  });

  // @req US-810, FR-1466, FR-1432
  it("mutes a button from its M", () => {
    card(button());
    expect(canMute(button(), show())).toBe(true);
    must(muteButton()).click();
    expect(sent).toEqual([{ type: "SetControlMute", control: "C", on: true }]);
  });

  // @req US-810, FR-1466
  it("runs nothing while a button or a colour row is muted", () => {
    const muted = button({ muted: true });
    expect(pressMessages(muted, show(), [])).toEqual([]);
    expect(releaseMessages({ ...muted, latch: false }, show(), [])).toEqual([]);
    const row = control("ColourRow", {
      muted: true,
      targets: [pars],
      colours: [{ name: "Blue", colour: { red: 0, green: 0, blue: 100 } }],
    });
    expect(rowPressMessages(row, show(), [], "Blue")).toEqual([]);
    card(muted);
    must(document.querySelector<HTMLButtonElement>(".press")).click();
    expect(sent).toEqual([]);
  });

  // @req FR-1466
  it("recalls nothing from a muted scene list", () => {
    card(control("SceneList", { muted: true }));
    must(document.querySelector<HTMLButtonElement>(".scenelist button")).click();
    expect(sent).toEqual([]);
  });

  // @req US-810, FR-1463
  it("lights the M of a muted card amber and dims the rest", () => {
    const el = card(button({ muted: true }));
    expect(el.classList.contains("muted")).toBe(true);
    expect(must(muteButton()).getAttribute("aria-pressed")).toBe("true");
    expect(cardRaw).toMatch(/\.live\.muted \.cardbody[^{]*\{[^}]*opacity/);
    expect(cardRaw).toMatch(/\.mute\[aria-pressed="true"\] \{[^}]*background: var\(--warn\)/i);
  });
});

describe("buttons", () => {
  // @req US-812, FR-1455
  it("takes white or near-black, whichever contrasts more", () => {
    expect(contrastInk("#FF2A1F")).toBe("var(--surface-deep)");
    expect(contrastInk("#5a0d0d")).toBe("var(--white)");
    expect(contrastInk("#fff6a0")).toBe("var(--surface-deep)");
  });

  // @req US-812, FR-1452, FR-1453, FR-1454, FR-1456
  it("is dimmed and hatched while off and full in its on colour while on", () => {
    const c = button({ fill: "#FF2A1F", symbol: "Play", on_symbol: "Stop" });
    const off = buttonLook(c, false);
    expect(off.fill).toBe(offFill("#FF2A1F"));
    expect(off.hatch).toContain("135deg");
    expect(off.symbol).toBe("Play");
    const on = buttonLook(c, true);
    expect(on.fill).toBe("#FF2A1F");
    expect(on.hatch).toBeUndefined();
    expect(on.symbol).toBe("Stop");
    expect(buttonLook({ ...c, on_fill: "Teal" }, true).fill).toBe("var(--control-teal)");
    expect(buttonLook(button({ symbol: "Fog" }), true).symbol).toBe("Fog");
    // Dark stripes on a light fill.
    expect(buttonLook(button({ fill: "#fff6a0" }), false).hatch).toContain("var(--black)");
    expect(buttonLook(button({ fill: "#5a0d0d" }), false).hatch).toContain("var(--white)");
  });

  // @req US-812, FR-1453, FR-1455, NFR-120
  it("dims a control colour of app.css while off, as it does a colour of its own", () => {
    const root = document.documentElement.style;
    root.setProperty("--control-teal", "#3fb8af");
    root.setProperty("--white", "#fff");
    try {
      const teal = button({ fill: "Teal" });
      expect(buttonLook(teal, false).fill).toBe(offFill("#3fb8af"));
      expect(buttonLook(teal, false).fill).toMatch(/^#[0-9a-f]{6}$/);
      expect(buttonLook(teal, true).fill).toBe("var(--control-teal)");
      expect(buttonLook(teal, true).ink).toBe(contrastInk("#3fb8af"));
      expect(contrastInk("var(--white)")).toBe("var(--surface-deep)");
    } finally {
      root.removeProperty("--control-teal");
      root.removeProperty("--white");
    }
  });

  // @req US-812, FR-1453, NFR-120
  it("lets the browser mix a colour whose value it cannot read", () => {
    expect(offFill("var(--control-teal)")).toBe(
      "color-mix(in srgb, var(--control-teal) 55%, var(--surface-2))",
    );
    expect(offFill("var(--control-teal)")).not.toContain("NaN");
  });

  // @req US-812, FR-1454
  it("draws an on button with a white ring and a glow", () => {
    card(
      button({ fill: "#FF2A1F" }),
      show({
        running_effects: ["Strobe"],
        effects: { instances: [{ name: "Strobe", definition: "D" }], definitions: [] },
      } as unknown as Partial<State>),
    );
    expect(document.querySelector(".live.on")).not.toBeNull();
    expect(cardRaw).toMatch(/\.live\.filled\.on \{[^}]*box-shadow:[^}]*inset[^}]*var\(--white\)/);
  });

  // @req US-812, FR-1457
  it("shows the symbol in the body with the title on top", () => {
    card(button({ symbol: "Fog" }));
    expect(document.querySelector('.cardbody svg[data-symbol="Fog"]')).not.toBeNull();
    expect(title()).toBe("Chase");
    expect(Object.keys(SYMBOLS)).toEqual([
      "Play",
      "Stop",
      "Pause",
      "Blackout",
      "Strobe",
      "Star",
      "Fog",
      "Bulb",
      "Left",
      "Right",
    ]);
    void unmount(mounted as NonNullable<typeof mounted>);
    mounted = undefined;
    document.body.innerHTML = "";
    card(button({ symbol: "Number", badge: 3 }));
    expect(text(document.querySelector(".cardbody .badge"))).toBe("3");
  });

  // @req US-812, FR-1452, FR-1456, FR-1457
  it("offers the colours, a hex field, a wheel, the symbols and the badge", () => {
    const layout = {
      name: "Desk",
      columns: 8,
      rows: 6,
      pages: [{ name: "Main", controls: [button({ symbol: "Number" })] }],
    };
    const edits: (typeof layout)[] = [];
    mounted = mount(ControlProperties, {
      target: document.body,
      props: liveProps({
        layout,
        page: 0,
        index: 0,
        show: show({ layouts: [layout] }),
        selection: [],
        send,
        onedit: (e: { layout: typeof layout }) => edits.push(e.layout),
        oncopy: () => undefined,
        onclose: () => undefined,
      }),
    });
    flushSync();
    const find = <T extends Element>(label: string) =>
      must(document.querySelector<T & Element>(`[aria-label="${label}"]`));
    const change = (label: string, v: string) => {
      const input = find<HTMLInputElement>(label);
      input.value = v;
      input.dispatchEvent(new Event("change", { bubbles: true }));
    };
    const last = () => edits.at(-1)?.pages[0]?.controls[0];
    change("Colour as hex", "#ff2a1f");
    expect(last()?.fill).toBe("#FF2A1F");
    const wheel = find<HTMLElement>("Colour wheel");
    wheel.getBoundingClientRect = () => ({ left: 0, top: 0, width: 100, height: 100 }) as DOMRect;
    wheel.setPointerCapture = () => undefined;
    wheel.dispatchEvent(
      new MouseEvent("pointerdown", { clientX: 100, clientY: 50, bubbles: true }),
    );
    expect(last()?.fill).toBe("#80FF00");
    find<HTMLButtonElement>("Teal").click();
    expect(last()?.fill).toBe("Teal");
    change("On colour as hex", "#ff0000");
    expect(last()?.on_fill).toBe("#FF0000");
    change("Off symbol", "Play");
    expect(last()?.symbol).toBe("Play");
    change("On symbol", "Stop");
    expect(last()?.on_symbol).toBe("Stop");
    change("Badge number", "7");
    expect(last()?.badge).toBe(7);
    change("Badge number", "100");
    expect(last()?.badge).toBe(99);
  });

  // @req US-812, FR-1458
  it("is one row high on the phone when it is one cell high", () => {
    const placed = phoneGrid([
      button({ name: "One" }),
      button({ name: "Two", x: 2, h: 2 }),
      control("Fader", { name: "F", x: 3 }),
    ]);
    expect(placed.map((c) => [c.name, c.h])).toEqual([
      ["One", 1],
      ["Two", 2],
      ["F", 2],
    ]);
    const el = card(
      button({ symbol: "Play" }),
      show(),
      PhoneControl as unknown as typeof LiveControl,
    );
    expect(el.classList.contains("onerow")).toBe(true);
    expect(document.querySelector('.cardtop svg[data-symbol="Play"]')).not.toBeNull();
    expect(document.querySelector(".cardfoot .cardtitle")).not.toBeNull();
    expect(value()).toBe("Off");
    expect(document.querySelector(".desc")).toBeNull();
    expect(document.querySelector(".cardbody")).toBeNull();
  });

  // @req US-812, FR-1467
  it("shows each scene of a scene list as a filled button", () => {
    card(control("SceneList", { colour: "Blue" }), show({ current_scene: "Chorus" }));
    const buttons = all(".scenelist button") as HTMLElement[];
    expect(buttons.map((b) => b.classList.contains("on"))).toEqual([false, true]);
    expect(buttons[0]?.style.backgroundImage).toContain("135deg");
    expect(buttons[1]?.style.backgroundImage).toBe("");
    expect(liveRaw).toMatch(/\.scenelist button\.on \{[^}]*box-shadow:[^}]*inset/);
  });
});

describe("colour strips", () => {
  const rgbOnly = () =>
    show({ fixtures: [fixture(1, "Par 1", ["Intensity", "Red", "Green", "Blue"], 1)] });

  // @req US-813, FR-1448
  it("shows only the parts the fixtures have, and all without fixtures", () => {
    const mixer = control("ColourMixer", {
      mixer: "RgbawUv",
      targets: [{ type: "Fixture", fixture: 1 }],
    });
    expect(shownParts(mixer, rgbOnly(), [])).toEqual(["Red", "Green", "Blue"]);
    expect(shownParts({ ...mixer, targets: [] }, rgbOnly(), [])).toHaveLength(6);
    expect(shownParts({ ...mixer, targets: [pars] }, show(), [])).toEqual([
      "Red",
      "Green",
      "Blue",
      "White",
    ]);
  });

  // @req US-813, FR-1447
  it("shows one strip per part of a mixer with its letter and level", () => {
    card(control("ColourMixer", { mixer: "RgbawUv" }));
    expect(all(".channels .strip-part")).toHaveLength(6);
    expect(text(document.querySelector(".channels .strip-part"))).toBe("R 0% 0");
  });

  // @req US-813, FR-1446
  it("puts the white, amber and UV strips of a picker beside the wheel", () => {
    card(control("ColourPicker", { mixer: "RgbawUv" }));
    const row = must(document.querySelector(".wheelrow"));
    expect(all(".part input", row)).toHaveLength(3);
    expect(row.querySelector(".wheel")).not.toBeNull();
    const amber = must(row.querySelector<HTMLInputElement>('[aria-label="Amber"]'));
    amber.value = "255";
    amber.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(text(row.querySelector(".part"))).toBe("A 100");
    expect(value()).toContain("A 100");
  });
});

describe("faders", () => {
  // @req US-895, FR-1596, FR-1602
  it.each([
    ["Live", "Fader", LiveControl],
    ["Live", "Knob", LiveControl],
    ["Phone", "Fader", PhoneControl],
    ["Phone", "Knob", PhoneControl],
  ] as const)("lets a master-only %s %s move", (_surface, kind, component) => {
    const master = control(kind, { name: "House", rows: [], targets: [] });
    const state = show({
      masters: [
        {
          input: { from: "Control", control: "House" },
          target: { type: "Group", group: "Pars" },
          attribute: "Intensity",
        },
        {
          input: { from: "Control", control: "House" },
          target: { type: "Group", group: "Pars" },
          attribute: "Red",
        },
        {
          input: { from: "Control", control: "House" },
          target: { type: "Fixture", fixture: 3 },
          attribute: "Intensity",
        },
      ],
    });
    const root = card(master, state, component as typeof LiveControl);
    expect(root.classList.contains("missing")).toBe(false);
    expect(subText(master, state)).toBe("Master: Pars + Spot 1");
    expect(root.textContent).not.toContain("No target");
    if (kind === "Fader") {
      const input = must(root.querySelector<HTMLInputElement>("input.fader-vertical"));
      expect(input.disabled).toBe(false);
      input.value = "45";
      input.dispatchEvent(new Event("input", { bubbles: true }));
    } else {
      const slider = must(root.querySelector<HTMLElement>('[role="slider"]'));
      expect(slider.getAttribute("aria-disabled")).toBe("false");
      expect(slider.tabIndex).toBe(0);
      slider.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    }
    expect(sent).toContainEqual({
      type: "SetControlLevel",
      control: "House",
      level: kind === "Fader" ? 45 : 1,
    });
  });

  // @req US-895, FR-1596, FR-1602
  it("keeps target text on a fader that also acts as a master and locks an unlinked fader", () => {
    const linked = fader({ name: "House", targets: [pars], rows: [] });
    const state = show({
      masters: [
        {
          input: { from: "Control", control: "House" },
          target: { type: "Fixture", fixture: 3 },
          attribute: "Intensity",
        },
      ],
    });
    card(linked, state);
    expect(subText(linked, state)).toBe("Pars");
  });

  // @req US-895, FR-1596, FR-1602
  it("locks a fader with neither targets nor master connections", () => {
    const root = card(fader({ rows: [], targets: [] }));
    expect(must(root.querySelector<HTMLInputElement>("input.fader-vertical")).disabled).toBe(true);
    expect(root.textContent).toContain("No target");
  });

  // @req US-814, FR-1460
  it("is a slim track with a cap at most 56 pixels wide", () => {
    card(fader());
    expect(document.querySelector(".cardbody .track input.fader-vertical")).not.toBeNull();
    expect(liveRaw).toContain("--fader-knob-across: min(56px, 100cqw)");
    expect(liveRaw).toContain("container-type: size");
  });

  const report: ValuesReport = {
    fixtures: [{ fixture: 2, output: [255, 255, 0, 0, 0], before: [255, 255, 0, 0, 0] }],
    channels: [],
    group_channels: [],
    outputs: [],
  } as unknown as ValuesReport;

  // @req US-814, FR-1462
  it("shows the colour of its track in the stripe while Automatic", () => {
    const f = fader({ colour: "Amber", targets: [pars], rows: [] });
    expect(knobStripe(f, show(), [], undefined)).toBe("var(--control-amber)");
    expect(knobStripe(f, show(), [], report)).toBe("var(--control-amber)");
    expect(knobStripe({ ...f, indicator: { type: "Off" } }, show(), [], report)).toBeUndefined();
  });

  // @req US-814, FR-1468
  it("shows the light of the first fixture where that is chosen", () => {
    const f = fader({
      colour: "Amber",
      targets: [{ type: "Fixture", fixture: 2 }],
      rows: [],
      indicator: { type: "FirstFixture" },
    });
    expect(knobStripe(f, show(), [], report)).toBe("rgb(255, 0, 0)");
    expect(knobStripe({ ...f, targets: [] }, show(), [], report)).toBeUndefined();
  });
});

describe("bodies that fit their cards", () => {
  // @req US-814, FR-1458, FR-1461
  it("sizes the number badge of a one-row button by the box of its symbol", () => {
    expect(cardRaw).toMatch(/\.rowsymbol \{[^}]*container-type: size;/);
    expect(liveRaw).toMatch(/\.badge \{[^}]*box-sizing: border-box;/);
    expect(liveRaw).toMatch(/\.badge \{[^}]*height: min\(32px, 100cqh\);/);
    expect(liveRaw).not.toMatch(/\.badge \{[^}]*min-height/);
  });

  // @req US-813, FR-1447
  it("sizes the cap of a mixer strip by the width of its strip", () => {
    expect(liveRaw).toMatch(/\.strip-part \{[^}]*container-type: inline-size;/);
    expect(liveRaw).toContain("--fader-knob-across: min(30px, 100cqw)");
  });

  // @req US-813
  it("keeps B beside the choice and the XY pad inside its body", () => {
    expect(liveRaw).toMatch(/\.ab \.b \{[^}]*flex-direction: row;/);
    expect(liveRaw).toMatch(/\.area \{[^}]*box-sizing: border-box;/);
  });
});
