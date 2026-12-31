// Mute of a Live control or an effect instance on the Live control, in the
// Signal flow and in Effects (US-705, ADR-0137).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import LiveControl from "../src/components/LiveControl.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import FlowPhoneChannel from "../src/components/FlowPhoneChannel.svelte";
import EffectsScreen from "../src/screens/EffectsScreen.svelte";
import PhoneEffects from "../src/phone/PhoneEffects.svelte";
import PhoneControl from "../src/phone/PhoneControl.svelte";
import { isSource, muteOfControl } from "../src/lib/mute";
import { canMute, hasMute } from "../src/lib/livecard";
import { forgetSearches } from "../src/lib/viewbar";
import type { ScreenContext } from "../src/screens/context";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { State } from "../src/protocol/State";
import { desk, flows } from "./fixtures/bycontrol";
import { channel, flowReport, flowShow, source } from "./fixtures/flow";
import { make, state } from "./fixtures/effectscreen";
import { liveProps } from "./fixtures/props.svelte";
import { show } from "./fixtures/show";
import { all, button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;
let sent: ClientMessage[] = [];
const send = (m: ClientMessage) => void sent.push(m);

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  sent = [];
  document.body.innerHTML = "";
  localStorage.clear();
  forgetSearches();
});

const fader: Control = {
  name: "Front",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  rows: [
    {
      target: { type: "Group", name: "Front" },
      drive: { to: "Attribute", attribute: "Intensity" },
      send: 100,
    },
  ],
};

function rig(controls: Control[], patch: Partial<State> = {}): State {
  return show({
    layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "Show", controls }] }],
    ...patch,
  });
}

function live(control: Control, patch: Partial<State> = {}) {
  mounted = mount(LiveControl, {
    target: document.body,
    props: { control, show: rig([control], patch), selection: [], send },
  });
  flushSync();
}

const badge = (within: ParentNode = document) => within.querySelector('[aria-label="muted"]');

describe("mute on the Live control", () => {
  // @req US-894, FR-1602, FR-1590
  it.each(["Fader", "Knob"] as const)(
    "keeps a moved %s at its server position through mute and unmute while fixtures show another value",
    (kind) => {
      const control: Control = {
        ...fader,
        name: "White fan",
        kind,
        rows: [
          {
            target: { type: "Group", name: "Pars" },
            drive: { to: "Attribute", attribute: "White" },
            send: 100,
          },
        ],
      };
      const changed = rig([control], {
        control_levels: [{ control: control.name, level: 70 }],
        fixtures: show().fixtures.map((fixture) =>
          fixture.id === 2 ? { ...fixture, levels: { White: 20 } } : fixture,
        ),
      });
      const props = liveProps({ control, show: changed, selection: [] as number[], send });
      mounted = mount(LiveControl, { target: document.body, props });
      flushSync();
      const position = () => {
        expect(text(must(document.querySelector(".val")))).toBe("70%");
        if (kind === "Fader") {
          expect(must(document.querySelector<HTMLInputElement>('input[type="range"]')).value).toBe(
            "70",
          );
        } else {
          expect(
            must(document.querySelector('[role="slider"]')).getAttribute("aria-valuenow"),
          ).toBe("70");
        }
      };
      position();
      props.control = { ...control, muted: true };
      flushSync();
      position();
      props.control = { ...control, muted: false };
      flushSync();
      position();
    },
  );

  // @req US-894, FR-1602, FR-1590
  it("lets a fader that was never moved follow the fixture value", () => {
    const control: Control = {
      ...fader,
      name: "White fan",
      rows: [
        {
          target: { type: "Group", name: "Pars" },
          drive: { to: "Attribute", attribute: "White" },
          send: 100,
        },
      ],
    };
    live(control, {
      fixtures: show().fixtures.map((fixture) =>
        fixture.id === 2 ? { ...fixture, levels: { White: 20 } } : fixture,
      ),
    });
    expect(must(document.querySelector<HTMLInputElement>('input[type="range"]')).value).toBe("20");
    expect(text(must(document.querySelector(".val")))).toBe("20%");
  });

  // @req US-894, FR-1602, FR-1590
  it("keeps a Channel value fader on the shared channel value", () => {
    const target = { type: "Channel" as const, universe: 1, channel: 1 };
    const control: Control = {
      ...fader,
      name: "Channel value",
      behaviour: "ChannelValue",
      rows: [{ target, drive: { to: "ChannelValue" } }],
    };
    live(control, {
      control_levels: [{ control: control.name, level: 70 }],
      channel_values: [{ target, level: 35, output: 20 }],
    });
    expect(must(document.querySelector<HTMLInputElement>('input[type="range"]')).value).toBe("35");
    expect(text(must(document.querySelector(".val")))).toBe("35%");
  });

  // @req US-889, FR-1282
  it("offers a small M that mutes the control", () => {
    live(fader);
    const mute = button("Mute Front");
    expect([text(mute), mute.getAttribute("aria-pressed")]).toEqual(["M", "false"]);
    click("Mute Front");
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Front", on: true });
  });

  // @req US-889, FR-1282, FR-1284
  it("shows a muted control dimmed with its badge and unmutes it", () => {
    live({ ...fader, muted: true });
    expect(document.querySelector(".muted")).not.toBeNull();
    expect(document.querySelector('input[type="range"]')).not.toBeNull();
    click("Mute Front");
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Front", on: false });
  });

  // @req US-890, FR-1591, FR-1432, FR-1466
  it("shows an active M on sources and press controls, a greyed M on other controls, and no M on displays or labels", () => {
    const pressControl: Control = {
      name: "Go",
      label: "Go",
      kind: "Button",
      x: 1,
      y: 1,
      w: 1,
      h: 1,
    };
    const tempo: Control = {
      ...fader,
      name: "Pace",
      rows: [{ target: { type: "Effect", name: "Beat" }, drive: { to: "Speed" }, send: 100 }],
    };
    const crossfader: Control = { name: "X", kind: "Crossfader", x: 1, y: 1, w: 3, h: 1 };
    const fed = state([make({ inputs: { Level: { from: "Control", control: "X" } } })]) as State;
    expect(isSource(rig([pressControl]), pressControl)).toBe(false);
    expect(isSource(rig([tempo]), tempo)).toBe(false);
    expect(isSource(rig([crossfader]), crossfader)).toBe(false);
    expect(isSource(fed, crossfader)).toBe(true);
    expect(isSource(rig([fader]), fader)).toBe(true);
    expect(canMute(fader, rig([fader]))).toBe(true);
    expect(canMute(pressControl, rig([pressControl]))).toBe(true);
    expect(canMute(crossfader, rig([crossfader]))).toBe(false);
    expect(canMute(crossfader, fed)).toBe(true);
    expect(canMute(tempo, rig([tempo]))).toBe(false);
    expect(canMute({ ...tempo, muted: true }, rig([tempo]))).toBe(true);
    for (const kind of ["Positions", "GoboWheel", "ColourPicker", "Fader"] as const) {
      const control: Control = { name: kind, kind, x: 1, y: 1, w: 1, h: 1 };
      expect(hasMute(control)).toBe(true);
      expect(canMute(control, rig([control]))).toBe(false);
    }
    for (const kind of ["Label", "LevelMeter"] as const) {
      const control: Control = { name: kind, kind, x: 1, y: 1, w: 1, h: 1 };
      expect(hasMute(control)).toBe(false);
    }
    live(pressControl);
    expect(button("Mute Go").hasAttribute("disabled")).toBe(false);
    click("Mute Go");
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Go", on: true });
  });
});

describe("mute on the phone", () => {
  // @req US-889, FR-1282, FR-1284
  it("offers the M on a fader card of the phone and dims it while muted", () => {
    mounted = mount(PhoneControl, {
      target: document.body,
      props: { control: { ...fader, muted: true }, show: rig([fader]), selection: [], send },
    });
    flushSync();
    const mute = button("Mute Front");
    expect(mute.getAttribute("aria-pressed")).toBe("true");
    expect(document.querySelector(".live.muted")).not.toBeNull();
    click("Mute Front");
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Front", on: false });
  });

  // @req US-890, FR-1591, FR-1602
  it("offers an active M on a phone fader connected only as a master", () => {
    const master: Control = {
      ...fader,
      name: "Master",
      label: "Master",
      rows: [],
    };
    mounted = mount(PhoneControl, {
      target: document.body,
      props: {
        control: master,
        show: rig([master], {
          masters: [
            {
              input: { from: "Control", control: "Master" },
              target: { type: "Group", group: "Front" },
              attribute: "Intensity",
            },
          ],
        }),
        selection: [],
        send,
      },
    });
    flushSync();
    const mute = button("Mute Master");
    expect(mute.hasAttribute("disabled")).toBe(false);
    click("Mute Master");
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Master", on: true });
  });

  // @req US-890, FR-1591
  it.each(["Speed", "Size"] as const)("greys M with a hint for an effect %s row", (to) => {
    const tempo: Control = {
      ...fader,
      name: to,
      label: to,
      rows: [{ target: { type: "Effect", name: "Beat" }, drive: { to } }],
    };
    mounted = mount(PhoneControl, {
      target: document.body,
      props: { control: tempo, show: rig([tempo]), selection: [], send },
    });
    flushSync();
    const mute = button(`Mute ${to}`);
    expect(mute.disabled).toBe(true);
    expect(mute.title).toMatch(/not available/i);
  });
});

describe("mute in the Signal flow", () => {
  const report = () => {
    const found = flowReport();
    must(found.fixtures[1]).channels[0] = channel("Intensity", 41, 30, [
      source("Fader 1", "Muted", 80),
      source("Fader 9", "Counts", 30),
    ]);
    return found;
  };
  const mutedShow = () => {
    const found = flowShow();
    const control = must(found.layouts[0]?.pages[0]?.controls[0]);
    control.muted = true;
    control.targets = [{ type: "Group", name: "Front wash" }];
    control.rows = [
      {
        target: { type: "Group", name: "Front wash" },
        drive: { to: "Attribute", attribute: "Intensity" },
        send: 100,
      },
    ];
    must(found.layouts[0]?.pages[0]).controls.push({ ...control, name: "Fader 9", muted: false });
    return found;
  };

  // @req US-889, FR-1281, FR-1284
  it("shows a muted row in its place, dimmed with a badge, and mutes from the row", () => {
    mounted = mount(SignalFlow, {
      target: document.body,
      props: {
        show: mutedShow(),
        send,
        report: report(),
        connected: true,
        phone: false,
        open: () => {},
      },
    });
    flushSync();
    all('button[aria-label^="Show the sources"], button[aria-expanded="false"]').forEach((b) =>
      (b as HTMLElement).click(),
    );
    flushSync();
    const rows = all("li.source.muted");
    expect(rows.length).toBeGreaterThan(0);
    const row = rows[0] as HTMLElement;
    expect(text(row)).toContain("muted");
    click("Mute Fader 1", row);
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Fader 1", on: false });
  });

  // @req US-889, FR-1281, FR-1478
  it("offers the toggle on the source rows of the phone", () => {
    mounted = mount(FlowPhoneChannel, {
      target: document.body,
      props: {
        show: mutedShow(),
        fixture: 2,
        channel: must(report().fixtures[1]?.channels[0]),
        found: true,
        ontoggle: () => {},
        send,
      } as never,
    });
    flushSync();
    expect(button("Mute Fader 9").title).toBe("Mute this source: it leaves the mix");
    click("Mute Fader 9");
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Fader 9", on: true });
  });

  // @req US-889, US-890, FR-1590, FR-1591, FR-1602
  it("offers the toggle for a master input and keeps stale mutes switchable", () => {
    const master: Control = {
      ...fader,
      name: "Master",
      rows: [],
    };
    const state = rig([master], {
      masters: [
        {
          input: { from: "Control", control: "Master" },
          target: { type: "Group", group: "Front" },
          attribute: "Intensity",
        },
      ],
    });
    expect(muteOfControl(state, "Master")?.toggle).toEqual({
      type: "SetControlMute",
      control: "Master",
      on: true,
    });
    expect(muteOfControl(rig([fader]), "Front")?.muted).toBe(false);
    // A mute that is on stays switchable, so that it can be cleared.
    const stale = { ...master, muted: true };
    expect(muteOfControl(rig([stale], { masters: state.masters }), "Master")?.toggle).toEqual({
      type: "SetControlMute",
      control: "Master",
      on: false,
    });
  });

  // @req US-889, FR-1281, FR-1284
  it("offers the toggle in the head of each card of a control in By control", () => {
    const show = desk();
    must(show.layouts[0]?.pages[0]?.controls[0]).muted = true;
    mounted = mount(SignalFlowByControl, {
      target: document.body,
      props: liveProps({
        show,
        send,
        connected: true,
        report: { query: { Fixtures: { fixtures: [1, 2, 3] } }, fixtures: flows() },
        onopenfixture: () => {},
      }),
    });
    flushSync();
    const card = must(document.querySelector('article[aria-label="Fader 1"]'));
    expect(card.classList.contains("muted")).toBe(true);
    click("Mute Fader 1", card);
    expect(sent).toContainEqual({ type: "SetControlMute", control: "Fader 1", on: false });
  });
});

const effects = () => state([make({ muted: true }), make({ name: "Other" })]);

function context(patch: Partial<ScreenContext> = {}): ScreenContext {
  return {
    show: effects(),
    send,
    layout: "wide",
    width: 1440,
    height: 900,
    panels: "side",
    selection: [],
    select: () => {},
    open: () => {},
    connected: true,
    section: undefined,
    ...patch,
  } as unknown as ScreenContext;
}

describe("mute in Effects", () => {
  // @req US-889, FR-1283, FR-1284
  it("mutes an instance from its row and dims its row and tree entry", () => {
    mounted = mount(EffectsScreen, { target: document.body, props: { ctx: context() } });
    flushSync();
    const row = must(document.querySelector('article[aria-label="Wash chase"]'));
    expect(row.classList.contains("muted")).toBe(true);
    const entry = must(document.querySelector('[data-instance="Wash chase"]'));
    expect(entry.classList.contains("muted")).toBe(true);
    expect(badge(entry)).not.toBeNull();
    expect(badge(must(document.querySelector('[data-instance="Other"]')))).toBeNull();
    click("Mute Other");
    click("Mute Wash chase");
    expect(sent).toContainEqual({ type: "SetEffectMute", instance: "Other", on: true });
    expect(sent).toContainEqual({ type: "SetEffectMute", instance: "Wash chase", on: false });
  });

  // @req US-889, FR-1283
  it("offers the toggle on the instance rows of the phone", () => {
    mounted = mount(PhoneEffects, { target: document.body, props: { ctx: context() } });
    flushSync();
    click("Mute Wash chase");
    expect(sent).toContainEqual({ type: "SetEffectMute", instance: "Wash chase", on: false });
  });
});
