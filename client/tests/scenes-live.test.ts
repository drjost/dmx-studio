// Scenes as snapshots of the Live controls in the client (US-650 to US-655)
// and the scene actions of buttons (US-641).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SceneBlock from "../src/components/SceneBlock.svelte";
import LiveControl from "../src/components/LiveControl.svelte";
import Scenes from "../src/Scenes.svelte";
import { statusView } from "../src/lib/displays";
import { buttonState, pressMessages, savesScene } from "../src/lib/controls";
import { MidiRouter } from "../src/lib/midi";
import { dropItem } from "../src/lib/pages";
import {
  changedOutside,
  controlTag,
  moveListed,
  partName,
  sceneSummary,
  statusText,
  toggleListed,
} from "../src/lib/scenes";
import { scenesView } from "../src/lib/scenesview.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { Scene } from "../src/protocol/Scene";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";
import { liveProps } from "./fixtures/props.svelte";
import { all, button, click, must, text } from "./fixtures/dom";

const scene = (name: string, patch: Partial<Scene> = {}): Scene => ({
  name,
  fade_ms: 2000,
  values: [],
  ...patch,
});

const fader: Control = {
  name: "Front",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  targets: [{ type: "Group", name: "Front" }],
};
const haze: Control = { ...fader, name: "Haze", x: 2 };

const layout = (controls: Control[]) => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [{ name: "Show", controls }],
});

function rig(patch: Partial<State> = {}): State {
  return show({
    layouts: [layout([fader, haze])],
    scenes: [
      scene("Default", { controls: { Front: 0, Haze: 0 } }),
      scene("Chorus", { controls: { Front: 80 } }),
    ],
    current_scene: "Chorus",
    ...patch,
  });
}

const sceneButton = (action: "RecallScene" | "PreviousScene" | "DefaultScene" | "SaveScene") =>
  ({
    name: "B",
    kind: "Button",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    press: [action === "RecallScene" ? { type: action, name: "Chorus" } : { type: action }],
  }) as Control;

let mounted: ReturnType<typeof mount> | undefined;
let sent: ClientMessage[] = [];
const send = (m: ClientMessage) => void sent.push(m);

beforeEach(() => {
  sent = [];
  scenesView.selected = null;
  scenesView.include = [];
});
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
});

function render<P extends Record<string, unknown>>(
  component: Parameters<typeof mount<P, Record<string, unknown>>>[0],
  props: P,
) {
  mounted = mount(component, { target: document.body, props });
  flushSync();
}

describe("the SCENE block", () => {
  // @req US-651, FR-1128
  it("says how the current scene stands", () => {
    expect(statusText(rig(), 0)).toBe("as saved");
    expect(statusText(rig({ scene_modified: true }), 0)).toBe("● modified");
    expect(statusText(rig({ scene_modified: true }), 1500)).toBe("fading 2 s");
  });

  // @req FR-1128, FR-1129, FR-1131
  it("recalls, saves a modified scene and saves as new", () => {
    render(SceneBlock, { show: rig({ scene_modified: true }), send, editable: true });

    const picker = must(document.querySelector("select"));
    picker.value = "Default";
    picker.dispatchEvent(new Event("change", { bubbles: true }));
    click("Save");
    click("Save as new");

    expect(sent).toEqual([
      { type: "RecallScene", name: "Default" },
      { type: "SaveCurrentScene", include: [] },
      { type: "SaveSceneAsNew" },
    ]);
  });

  // @req US-655, FR-1139
  it("keeps the scene choices when editing is disabled", () => {
    render(SceneBlock, { show: rig(), send, editable: false });

    expect(all("button")).toHaveLength(0);
    // @req FR-1419
    expect(all("option").map((o) => text(o))).toEqual(["No scene", "Default", "Chorus"]);
  });
});

describe("the countdown of a recall in the SCENE block", () => {
  // The status text of a SCENE block whose parent hands it new states.
  function fadingBlock(patch: Partial<State> = {}, editable = true) {
    vi.useFakeTimers();
    const props = liveProps({ show: rig(patch), send, editable });
    render(SceneBlock, props);
    return {
      status: () => text(document.querySelector(".status")),
      publish(next: Partial<State>) {
        props.show = rig(next);
        flushSync();
      },
      wait(ms: number) {
        vi.advanceTimersByTime(ms);
        flushSync();
      },
    };
  }

  // Another message of the server leaves the time of the recall as it was.
  const other = (level: number): Partial<State> => ({
    scene_fading_ms: 2000,
    control_levels: [{ control: "Haze", level }],
  });

  function countsOnce(editable: boolean) {
    const block = fadingBlock({ scene_fading_ms: 2000 }, editable);
    expect(block.status()).toBe("fading 2 s");

    block.wait(1000);
    block.publish(other(10));
    expect(block.status()).toBe("fading 1 s");

    block.wait(1200);
    expect(block.status()).toBe("as saved");
    block.publish(other(20));
    expect(block.status()).toBe("as saved");
    block.wait(1000);
    expect(block.status()).toBe("as saved");
  }

  // @req US-651, FR-1128
  it("counts once, whatever else changes in later states", () => {
    countsOnce(true);
  });

  // @req US-655, FR-1139
  it("counts once with editing disabled", () => {
    countsOnce(false);
  });

  // @req US-651, FR-1128
  it("starts anew for a new recall and ends with a state without a fade", () => {
    const block = fadingBlock({ scene_fading_ms: 2000 });
    block.wait(1000);

    block.publish({ scene_fading_ms: 5000 });
    expect(block.status()).toBe("fading 5 s");

    block.publish({});
    expect(block.status()).toBe("as saved");

    block.publish({ scene_fading_ms: 2000 });
    expect(block.status()).toBe("fading 2 s");
  });

  // @req US-651, FR-1128
  it("starts anew for a recall of another scene with the same time during a fade", () => {
    const block = fadingBlock({ scene_fading_ms: 2000 });
    block.wait(1400);
    expect(block.status()).toBe("fading 1 s");

    block.publish({ scene_fading_ms: 2000, current_scene: "Default" });

    expect(block.status()).toBe("fading 2 s");
  });

  // @req US-651, FR-1128
  it("never shows more seconds than the fade lasts", () => {
    const block = fadingBlock();
    // Between two ticks of the 200 ms timer.
    block.wait(150);

    block.publish({ scene_fading_ms: 2000 });

    expect(block.status()).toBe("fading 2 s");
  });
});

describe("the Scenes panel", () => {
  // @req US-652, FR-1133, FR-1134, FR-1136
  it("lists Default first, shows the contents without recalling and edits the parts", () => {
    render(Scenes, { show: rig(), selection: [], send });

    expect(all(".scenes .pick").map((b) => text(b))[0]).toMatch(/^Default/);
    must(all(".scenes .pick")[1] as HTMLButtonElement).click();
    flushSync();
    expect(sent).toEqual([]);
    expect(scenesView.selected).toBe("Chorus");
    const ticks = all(".contents .parts input") as HTMLInputElement[];
    expect(ticks[1]?.checked).toBe(false);
    must(ticks[1]).click();
    button("Rename");
    button("Delete");
    button("Timing");

    expect(sent).toEqual([
      {
        type: "SetScenePart",
        scene: "Chorus",
        part: { type: "Control", name: "Haze" },
        on: true,
      },
    ]);
    click("Recall Default");
    expect(sent.at(-1)).toEqual({ type: "RecallScene", name: "Default" });
  });

  // @req FR-1126, FR-1134
  it("locks the ticks of the Default scene and offers neither Rename nor Delete", () => {
    scenesView.selected = "Default";
    render(Scenes, { show: rig(), selection: [1], send });

    expect((all(".contents .parts input") as HTMLInputElement[]).every((i) => i.disabled)).toBe(
      true,
    );
    expect(() => button("Delete")).toThrow();
    expect(() => button("Keep only the selected fixtures")).toThrow();
  });

  // @req US-651, FR-1130
  it("offers what changed outside the scene for the next Save", () => {
    const state = rig({ changed_parts: [{ type: "Control", name: "Haze" }] });
    expect(changedOutside(state)).toEqual([{ type: "Control", name: "Haze" }]);
    render(Scenes, { show: state, selection: [], send });

    click("Haze");

    expect(scenesView.include).toEqual([{ type: "Control", name: "Haze" }]);
  });
});

describe("the Live page", () => {
  // @req US-652, FR-1135
  it("tags the controls with what the selected scene stores and what changed", () => {
    expect(controlTag(rig(), "Chorus", "Front")).toEqual({
      framed: true,
      text: "in Chorus: 80%",
    });
    const changed = rig({ changed_parts: [{ type: "Control", name: "Haze" }] });
    expect(controlTag(changed, "Chorus", "Haze")?.text).toBe("changed · not in Chorus");
    scenesView.selected = "Chorus";
    render(LiveControl, { control: fader, show: rig(), selection: [], send });
    expect(text(document.querySelector(".scenetag"))).toBe("in Chorus: 80%");
  });

  // @req US-654, FR-1137
  it("lights a scene button while its scene is current and blinks it while modified", () => {
    const b = sceneButton("RecallScene");
    expect(buttonState(b, rig(), false)).toBe("Active");
    expect(buttonState(b, rig({ scene_modified: true }), false)).toBe("Modified");
    expect(sceneSummary(scene("Chorus", { controls: { Front: 80 } }))).toBe("1 part · 2 s");
    render(LiveControl, {
      control: b,
      show: rig({ current_scene: "Default" }),
      selection: [],
      send,
    });
    expect(text(document.querySelector(".press"))).toContain("1 part · 2 s");
  });

  // @req US-654, FR-1138
  it("shows a scene list that recalls, with the chosen scenes in their order", () => {
    const list: Control = {
      name: "L",
      kind: "SceneList",
      x: 1,
      y: 1,
      w: 2,
      h: 3,
      scenes: ["Chorus", "Default"],
    };
    render(LiveControl, { control: list, show: rig(), selection: [], send });

    const buttons = all(".scenelist button") as HTMLButtonElement[];
    expect(buttons.map((b) => text(b))).toEqual(["Chorus", "Default"]);
    expect(buttons[0]?.getAttribute("aria-pressed")).toBe("true");
    must(buttons[1]).click();

    expect(sent).toEqual([{ type: "RecallScene", name: "Default" }]);
    expect(toggleListed(["A"], "B")).toEqual(["A", "B"]);
    expect(toggleListed(["A", "B"], "A")).toEqual(["B"]);
    expect(moveListed(["A", "B"], 1, -1)).toEqual(["B", "A"]);
  });

  // @req FR-1138
  it("refuses targets on a scene list and a scene on a fader", () => {
    const list = { ...fader, name: "L", kind: "SceneList", targets: [] } as Control;
    const item = { type: "Scene", name: "Chorus" } as const;
    expect(dropItem(layout([list]), 0, 1, 1, item).error).toMatch(/properties/);
    expect(dropItem(layout([fader]), 0, 1, 1, item).error).toMatch(/no fader/);
  });
});

describe("the Status display", () => {
  // @req US-655, FR-1146
  it("says that the current scene is modified", () => {
    const state = rig({ status_scene: "Chorus", scene_modified: true });
    expect(statusView(state, 0).scene).toBe("Chorus modified");
  });
});

describe("MIDI after a recall", () => {
  // @req US-650, FR-1124
  it("ignores a fader until it is moved through the recalled level", () => {
    const state = rig({
      recalled_controls: ["Front"],
      control_levels: [{ control: "Front", level: 50 }],
      midi_links: [
        {
          input: { device: "d", kind: "ControlChange", channel: 1, number: 7 },
          link: { type: "Group", name: "Front" },
        },
      ],
    });
    const router = new MidiRouter(send);
    router.update(state, []);
    const move = (value: number) => router.receive("d", [0xb0, 7, value]);

    move(10);
    move(30);
    expect(sent).toEqual([]);
    move(80);
    move(90);
    expect(sent.map((m) => m.type)).toEqual(["SetGroup", "SetGroup"]);
    expect(sent.every((m) => m.type === "SetGroup" && m.attribute === "Intensity")).toBe(true);
  });
});

describe("scene actions of buttons", () => {
  // @req US-641, FR-1063, FR-1064
  it("recall the previous and the Default scene", () => {
    expect(pressMessages(sceneButton("PreviousScene"), rig(), [])).toEqual([
      { type: "RecallPreviousScene" },
    ]);
    expect(pressMessages(sceneButton("DefaultScene"), rig(), [])).toEqual([
      { type: "RecallScene", name: "Default" },
    ]);
  });

  // @req US-641, FR-1065
  it("saves only where the show allows it, after a hold of 1 s", () => {
    const b = sceneButton("SaveScene");
    expect(savesScene(b)).toBe(true);
    expect(pressMessages(b, rig(), [])).toEqual([]);
    vi.useFakeTimers();
    render(LiveControl, { control: b, show: rig({ buttons_save: true }), selection: [], send });
    const press = must(document.querySelector(".press"));

    press.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    vi.advanceTimersByTime(500);
    press.dispatchEvent(new KeyboardEvent("keyup", { key: "Enter", bubbles: true }));
    vi.advanceTimersByTime(1000);
    expect(sent).toEqual([]);

    press.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    vi.advanceTimersByTime(1000);
    flushSync();
    expect(sent).toEqual([{ type: "SaveCurrentScene", include: [], button: true }]);
    expect(text(press)).toContain("Saved");
  });

  // @req FR-1065
  it("says on the button that saving is not allowed", () => {
    render(LiveControl, { control: sceneButton("SaveScene"), show: rig(), selection: [], send });

    expect(text(document.querySelector(".press"))).toContain(
      "Scene saving is off (Settings › Scenes)",
    );
  });
});

describe("the name of a control part of a scene", () => {
  /** How the Scenes panel names the part of "Fader 1" with this label. */
  function named(label: string) {
    const fader = { name: "Fader 1", label, kind: "Fader", x: 1, y: 1, w: 1, h: 3 };
    const layouts = [{ name: "Live", pages: [{ name: "Page 1", controls: [fader] }] }];
    const s = show({ layouts } as unknown as Partial<State>);
    return partName(s, { type: "Control", name: "Fader 1" });
  }

  // @req FR-1130, FR-1134, FR-396
  it("is its Live label", () => {
    expect(named("Stage wash")).toBe("Stage wash");
  });

  // @req FR-1130, FR-1134, FR-396
  it.each(["", "   "])("is its internal name where the label is %j", (label) => {
    expect(named(label)).toBe("Fader 1");
  });
});
