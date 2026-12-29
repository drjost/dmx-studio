// Scene parts of XY pads, colour mixers and picker sliders (US-870) and the
// rows of a pad or mixer that feed the inputs of an effect (US-871).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import LinkRows from "../src/components/LinkRows.svelte";
import LiveControl from "../src/components/LiveControl.svelte";
import { nextDrive, rowChoices, rowLines } from "../src/lib/linkpanel";
import { controlTag, holds, partCount, partName, showParts, storedText } from "../src/lib/scenes";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { LinkRow } from "../src/protocol/LinkRow";
import type { RowOutput } from "../src/protocol/RowOutput";
import type { Scene } from "../src/protocol/Scene";
import type { State } from "../src/protocol/State";
import { at, show } from "./fixtures/show";
import { must, text } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";

const pars = { type: "Group", name: "Pars" } as const;
const circle = { type: "Effect", name: "Circle" } as const;

const output = (o: RowOutput, attribute: "Pan" | "Tilt" | "Red" | "White"): LinkRow => ({
  target: pars,
  drive: { to: "Output", output: o, attribute },
});
const feed = (o: RowOutput, name: string): LinkRow => ({
  target: circle,
  drive: { to: "Feed", output: o, name },
});

const control = (name: string, kind: Control["kind"], extra: Partial<Control> = {}): Control => ({
  name,
  kind,
  x: 1,
  y: 1,
  w: 2,
  h: 2,
  ...extra,
});

const pad = control("Pad", "PositionPad", { rows: [output("X", "Pan"), output("Y", "Tilt")] });
const mixer = control("Wash", "ColourMixer", { w: 3, rows: [output("Red", "Red")] });
const loose = control("Loose", "PositionPad");

const scene: Scene = {
  name: "Chorus",
  fade_ms: 2000,
  values: [],
  outputs: { Pad: { X: 40, Y: 75 }, Wash: { Red: 100, Green: 0, Blue: 0 } },
};

const state = (patch: Partial<State> = {}): State =>
  show({
    layouts: [
      {
        name: "Desk",
        columns: 8,
        rows: 6,
        pages: [{ name: "Show", controls: [pad, mixer, loose] }],
      },
    ],
    scenes: [scene],
    ...patch,
  });

let mounted: ReturnType<typeof mount> | undefined;
afterEach(() => {
  if (mounted) void unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

describe("the parts of pads and mixers in a scene", () => {
  // @req US-870, FR-1520
  it("lists controls with rows as parts and leaves those without rows out", () => {
    const parts = showParts(state()).filter((p) => p.type === "Control");
    expect(parts.map((p) => partName(state(), p))).toEqual(["Pad", "Wash"]);
  });

  // @req US-870, FR-1520, FR-1134
  it("says what a scene stores of them and counts each as one part", () => {
    const part = { type: "Control", name: "Pad" } as const;
    expect(holds(scene, part)).toBe(true);
    expect(storedText(scene, part)).toBe("X 40% · Y 75%");
    expect(storedText(scene, { type: "Control", name: "Wash" })).toBe("R 100% · G 0% · B 0%");
    expect(partCount(scene)).toBe(2);
    expect(controlTag(state({ current_scene: "Chorus" }), "Chorus", "Pad")?.text).toBe(
      "in Chorus: X 40% · Y 75%",
    );
  });
});

describe("a pad and a mixer on the Live page", () => {
  const sent: ClientMessage[] = [];
  const render = (c: Control, patch: Partial<State>) => {
    const props = liveProps({
      control: c,
      show: state(patch),
      selection: [] as number[],
      send: (m: ClientMessage) => void sent.push(m),
    });
    mounted = mount(LiveControl, { target: document.body, props });
    flushSync();
    return props;
  };

  // @req US-870, FR-1521
  it("shows the pad at the values the server holds", () => {
    const props = render(pad, {
      control_outputs: [
        {
          control: "Pad",
          outputs: [
            { output: "X", level: 40 },
            { output: "Y", level: 75 },
          ],
        },
      ],
    });
    expect(text(document.body)).toContain("Pan 40% · Tilt 75%");

    props.show = state({
      control_outputs: [
        {
          control: "Pad",
          outputs: [
            { output: "X", level: 10 },
            { output: "Y", level: 20 },
          ],
        },
      ],
    });
    flushSync();
    expect(text(document.body)).toContain("Pan 10% · Tilt 20%");
  });

  // @req US-870, FR-1521
  it("shows the strips of a mixer at the values the server holds", () => {
    render(mixer, {
      control_outputs: [{ control: "Wash", outputs: [{ output: "Red", level: 40 }] }],
    });
    expect(must(document.querySelector<HTMLInputElement>('input[aria-label="Red"]')).value).toBe(
      "102",
    );
  });
});

describe("the rows of a pad that feed an effect", () => {
  const effects = (inputs: { name: string; kind: "Dmx8" | "Switch" }[]) =>
    ({
      definitions: [
        {
          name: "Move",
          outputs: [],
          inputs: inputs.map((i) => ({ name: i.name, kind: { type: i.kind }, default: 0 })),
          steps: [],
        },
      ],
      instances: [{ name: "Circle", definition: "Move", targets: [], inputs: {} }],
    }) as unknown as NonNullable<State["effects"]>;
  const both = () =>
    state({
      effects: effects([
        { name: "Centre pan", kind: "Dmx8" },
        { name: "On", kind: "Switch" },
        { name: "Centre tilt", kind: "Dmx8" },
      ]),
    });

  // @req US-871, FR-1522
  it("offers the inputs without Switch inputs and words the row", () => {
    const c = control("Pad", "PositionPad", { rows: [feed("X", "Centre pan")] });
    const row = at(c.rows, 0);
    expect(rowChoices(both(), c, row).map((x) => x.text)).toEqual(["Centre pan", "Centre tilt"]);
    expect(nextDrive(both(), c, row)).toEqual({ to: "Feed", output: "X", name: "Centre tilt" });
    expect(rowLines(both(), c)).toEqual(["Circle · X → Centre pan · 100 %"]);
  });

  // @req US-871, FR-1522, FR-1225
  it("changes the output of a row", () => {
    const sent: ClientMessage[] = [];
    const c = control("Pad", "PositionPad", { rows: [feed("X", "Centre pan")] });
    mounted = mount(LinkRows, {
      target: document.body,
      props: {
        layout: { name: "Desk", columns: 8, rows: 6, pages: [] },
        control: c,
        show: both(),
        list: "effects",
        send: (m: ClientMessage) => void sent.push(m),
      },
    });
    flushSync();
    const select = must(
      document.querySelector<HTMLSelectElement>(
        'select[aria-label="Output of Circle · X → Centre pan"]',
      ),
    );
    select.value = "Y";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    expect(sent).toEqual([
      {
        type: "SetRow",
        layout: "Desk",
        control: "Pad",
        index: 0,
        row: feed("Y", "Centre pan"),
      },
    ]);
  });

  // @req US-871, FR-1522
  it("says that an instance with only switches has no inputs to feed", () => {
    mounted = mount(LinkRows, {
      target: document.body,
      props: {
        layout: { name: "Desk", columns: 8, rows: 6, pages: [] },
        control: control("Pad", "PositionPad", { targets: [circle] }),
        show: state({ effects: effects([{ name: "On", kind: "Switch" }]) }),
        list: "effects",
        send: () => {},
      },
    });
    flushSync();
    expect(text(document.querySelector('[aria-label="Circle"]'))).toContain("No inputs to feed");
  });
});
