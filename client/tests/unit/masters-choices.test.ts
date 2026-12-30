// What the chooser of a master offers beyond faders: group faders, effect
// outputs, muted inputs and the two scopes; and how it closes (US-894).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import MasterChooser from "../../src/components/MasterChooser.svelte";
import { masterChoices, takesMasters } from "../../src/lib/masters";
import type { State } from "../../src/protocol/State";
import { must } from "../fixtures/dom";
import { fixture, show } from "../fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

const pars = [fixture(1, "PAR 1", ["Intensity", "Red"], 1), fixture(2, "PAR 2", ["Intensity"], 3)];

function desk(patch: Record<string, unknown> = {}): State {
  return show({
    fixtures: pars,
    groups: [{ name: "PARs", fixtures: [1, 2] }],
    layouts: [
      {
        name: "Desk",
        columns: 8,
        rows: 6,
        pages: [
          {
            name: "Main",
            controls: [{ name: "Dim", kind: "Knob", x: 1, y: 1, w: 1, h: 1, muted: true }],
          },
        ],
      },
    ],
    effects: {
      definitions: [{ name: "Pulse", inputs: [], outputs: [{ name: "Level", lane: "Intensity" }] }],
      instances: [
        { name: "Slow", definition: "Pulse", targets: [{ type: "Group", group: "PARs" }] },
        { name: "Idle", definition: "Pulse", targets: [] },
      ],
    },
    running_effects: ["Slow"],
    ...patch,
  } as unknown as Partial<State>);
}

const named = (state: State, attribute: "Intensity" | "Red", label: string) =>
  must(masterChoices(state, 1, attribute).find((c) => c.label === label));

describe("the choices of a master beyond faders", () => {
  // @req FR-1598
  it("takes masters only on channels that give light", () => {
    expect(takesMasters("UV")).toBe(true);
    expect(takesMasters("Cyan")).toBe(false);
  });

  // @req FR-1602
  it("counts a muted knob and an effect that does not run as 100%", () => {
    expect(named(desk(), "Red", "Dim")).toMatchObject({ level: 100, off: "muted" });
    expect(named(desk(), "Red", "Idle · Level")).toMatchObject({ level: 100, off: "not running" });
  });

  // @req FR-1596
  it("takes an effect output as a source only on the channels its name or choice drives", () => {
    const state = desk({
      effects: {
        definitions: [
          {
            name: "Pulse",
            inputs: [],
            outputs: [
              { name: "Intensity", lane: "Speed" },
              { name: "Level", lane: "Intensity" },
              { name: "Wave", lane: "Level" },
            ],
          },
        ],
        instances: [
          {
            name: "Slow",
            definition: "Pulse",
            targets: [{ type: "Group", group: "PARs" }],
            channels: { Wave: [{ channels: [{ to: "Attribute", attribute: "Intensity" }] }] },
          },
        ],
      },
    });
    expect(named(state, "Intensity", "Slow · Intensity").disabled).toMatch(/source/);
    expect(named(state, "Intensity", "Slow · Level").disabled).toBeUndefined();
    expect(named(state, "Intensity", "Slow · Wave").disabled).toMatch(/source/);
    expect(named(state, "Red", "Slow · Intensity").disabled).toBeUndefined();
  });

  // @req FR-1599
  it("lets a master of one fixture be connected for the group too", () => {
    const state = desk({
      masters: [
        {
          input: { from: "Control", control: "Dim" },
          target: { type: "Fixture", fixture: 1 },
          attribute: "Red",
        },
      ],
    });
    expect(named(state, "Red", "Dim").disabled).toBeUndefined();
    const own = masterChoices(state, 1, "Red", { target: { type: "Fixture", fixture: 1 } });
    expect(must(own.find((c) => c.label === "Dim")).disabled).toMatch(/master/);
  });
});

describe("the chooser", () => {
  // @req US-894, NFR-057
  it("closes on Escape without connecting anything", () => {
    const send = vi.fn();
    const onclose = vi.fn();
    mounted = mount(MasterChooser, {
      target: document.body,
      props: {
        show: desk({ effects: {} }),
        send,
        fixture: must(pars[0]),
        attribute: "Intensity",
        name: "Intensity",
        channels: [],
        onclose,
      },
    });
    flushSync();

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

    expect(onclose).toHaveBeenCalledOnce();
    expect(send).not.toHaveBeenCalled();
  });
});
