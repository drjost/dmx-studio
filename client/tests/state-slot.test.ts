// The state slot and "No scene" in the client (US-802, US-805) and the master
// icon (US-804).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import app from "../src/App.svelte?raw";
import MasterMark from "../src/components/MasterMark.svelte";
import SceneBlock from "../src/components/SceneBlock.svelte";
import Scenes from "../src/Scenes.svelte";
import { ACTION_KINDS } from "../src/lib/buttonactions";
import { operateButton, pressMessages } from "../src/lib/controls";
import { statusView } from "../src/lib/displays";
import { midiFunctions, MidiRouter } from "../src/lib/midi";
import { messages } from "../src/lib/messages.svelte";
import { actionName } from "../src/lib/pages";
import { scenesToggle } from "../src/lib/scenes";
import type { Action } from "../src/protocol/Action";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";
import { all, button, click, must, text } from "./fixtures/dom";

const rig = (patch: Partial<State> = {}): State =>
  show({ scenes: [{ name: "Default", fade_ms: 2000, values: [] }], ...patch });

const act = (...press: Action[]): Control => ({
  name: "B",
  kind: "Button",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  press,
});

let mounted: ReturnType<typeof mount> | undefined;
let sent: ClientMessage[] = [];
const send = (m: ClientMessage) => void sent.push(m);
const notices = () =>
  [messages.current, ...messages.history.earlier]
    .map((notice) => notice?.text)
    .filter((label): label is string => label !== undefined);

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  sent = [];
  messages.reset();
  document.body.innerHTML = "";
});

function render<P extends Record<string, unknown>>(
  component: Parameters<typeof mount<P, Record<string, unknown>>>[0],
  props: P,
) {
  mounted = mount(component, { target: document.body, props });
  flushSync();
}

describe("the actions Save state, Recall state and No scene", () => {
  // @req US-802, US-805, FR-1411, FR-1509
  it("send their messages and are offered to buttons under their names", () => {
    const actions: Action[] = [{ type: "SaveState" }, { type: "RecallState" }, { type: "NoScene" }];
    expect(actions.map((a) => pressMessages(act(a), rig(), [])[0]?.type)).toEqual([
      "SaveState",
      "RecallState",
      "LeaveScene",
    ]);
    expect(actions.map((a) => ACTION_KINDS[a.type].name)).toEqual([
      "Save state",
      "Recall state",
      "No scene",
    ]);
    expect(actions.map((a) => actionName(a))).toEqual(["Save state", "Recall state", "No scene"]);
  });

  // @req US-805, FR-1509
  it("sends nothing but the request to leave the scene, so no value changes", () => {
    const messages = pressMessages(act({ type: "NoScene" }), rig({ current_scene: "Default" }), []);
    expect(messages).toEqual([{ type: "LeaveScene" }]);
  });

  // @req US-802, FR-1615
  it("says that the state was saved or recalled, or that none is saved", () => {
    operateButton(act({ type: "RecallState" }), rig(), [], true, send);
    operateButton(act({ type: "SaveState" }), rig(), [], true, send);
    operateButton(act({ type: "RecallState" }), rig({ state_saved: true }), [], true, send);
    expect(notices()).toEqual(["State recalled", "State saved", "No state saved"]);
  });

  // @req US-802, US-805, FR-1412, FR-1421
  it("are functions a MIDI button can be linked to", () => {
    const wanted = ["Save state", "Recall state", "No scene"];
    const offered = midiFunctions(rig()).filter((f) => wanted.includes(f.label));
    expect(offered.map((f) => f.label)).toEqual(wanted);

    const router = new MidiRouter(send);
    router.update(
      rig({
        midi_links: offered.map((f, number) => ({
          input: { device: "d", kind: "Note", channel: 1, number },
          link: f.link,
        })),
      }),
      [],
    );
    for (const number of [0, 1, 2]) {
      router.receive("d", [0x90, number, 100]);
      router.receive("d", [0x80, number, 0]);
    }
    expect(sent.map((m) => m.type)).toEqual(["SaveState", "RecallState", "LeaveScene"]);
    expect(notices()).toEqual(["No state saved", "State saved"]);
  });
});

describe("No scene", () => {
  // @req US-805, FR-1419, FR-1420
  it("is the first choice of the scene picker and shown while no scene is current", () => {
    render(SceneBlock, { show: rig(), send, editable: true });
    const select = must(document.querySelector("select"));
    expect(all("option", select).map((o) => text(o))).toEqual(["No scene", "Default"]);
    expect(select.value).toBe("");
    expect(text(document.querySelector("[role=status]"))).toBe("No scene");
    expect(button("Save").disabled).toBe(true);
    expect(button("Save as new").disabled).toBe(false);
  });

  // @req US-805, FR-1419
  it("is sent when it is chosen in the picker", () => {
    render(SceneBlock, { show: rig({ current_scene: "Default" }), send, editable: true });
    const select = must(document.querySelector("select"));
    select.value = "";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    expect(sent).toEqual([{ type: "LeaveScene" }]);
  });

  // @req US-805, FR-1419, FR-1420
  it("is the first entry of the Scenes panel, above Default", () => {
    render(Scenes, { show: rig({ current_scene: "Default" }), selection: [], send });
    const first = must(document.querySelector("ul.scenes li"));
    expect(text(first)).toContain("No scene");
    expect(text(first)).not.toContain("current");
    click("Recall No scene");
    expect(sent).toEqual([{ type: "LeaveScene" }]);
  });

  // @req FR-1420
  it("is named by the Scenes toggle and Status displays", () => {
    expect(scenesToggle(rig(), true)).toBe("Scenes · No scene");
    expect(scenesToggle(rig({ current_scene: "Default" }), true)).toBe("Scenes · Default");
    expect(scenesToggle(rig(), false)).toBe("Scenes");
    expect(statusView(rig(), 0).scene).toBe("No scene");
  });
});

describe("the master icon", () => {
  const title = "This device is the master device";

  // @req US-804, FR-1416, FR-1417
  it("shows on the master device only and opens its settings", () => {
    const open = vi.fn();
    render(MasterMark, { master: false, onopen: open });
    expect(document.querySelector("button")).toBeNull();
    void unmount(must(mounted));
    render(MasterMark, { master: true, onopen: open });
    const mark = button(title);
    expect(mark.title).toBe(title);
    expect(mark.querySelector("svg")).not.toBeNull();
    expect(text(mark)).toBe("");
    mark.click();
    expect(open).toHaveBeenCalledOnce();
  });

  // @req US-804, FR-1416, FR-1417, FR-1633
  it("keeps the clickable mark on desktop and a passive indicator on the phone", () => {
    expect(app.match(/<MasterMark /g)).toHaveLength(1);
    expect(app).toMatch(
      /<span\s+class="crown"\s+role="img"\s+aria-label="This device is the master device"/,
    );
  });
});
