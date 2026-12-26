// Route and link views show a raw channel of a fixture by the name from the
// fixture definition (FR-714); the stored and sent value stays "Raw:n".
import { describe as suite, expect, it } from "vitest";
import { describe } from "../src/lib/chains";
import { channelName, routeOptions } from "../src/lib/channelnames";
import { fixtureDetail, matrixCell, matrixRows } from "../src/lib/linking";
import { buildTree, pickerEntries } from "../src/lib/targetpicker";
import type { Control } from "../src/protocol/Control";
import type { Device } from "../src/protocol/Device";
import type { State } from "../src/protocol/State";
import { fixture, show } from "./fixtures/show";

const detail = (name?: string) => ({
  default: 0,
  fine_of: null,
  ranges: [],
  ...(name ? { name } : {}),
});

function rig(): State {
  return show({
    fixture_types: [
      {
        name: "Par",
        modes: [
          {
            name: "Standard",
            channels: ["Intensity", "Raw:2", "Raw:3", "Raw:4", "Raw:5"],
            details: [detail(), detail("Strobe"), detail("Macro"), detail("Macro"), detail()],
          },
        ],
      },
    ] as unknown as State["fixture_types"],
    fixtures: [fixture(1, "Par 1", ["Intensity", "Raw:2", "Raw:3", "Raw:4", "Raw:5"], 1)],
    groups: [{ name: "Front", fixtures: [1] }],
    group_channels: [
      {
        group: "Front",
        offered: [],
        channels: [
          {
            name: "Raw(2)",
            label: "Strobe",
            kind: "Automatic",
            changed: false,
            attribute: "Raw:2",
            routes: [{ fixture: 1, attribute: "Raw:2", scale: 100, invert: false }],
            processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
          },
        ],
      },
    ],
  });
}

suite("raw channel names in route and link views", () => {
  // @req FR-714, FR-357
  it("are offered in the route dropdowns by name, with the stored value unchanged", () => {
    expect(routeOptions(rig(), 1)).toEqual([
      { value: "Intensity", label: "Intensity" },
      { value: "Raw:2", label: "Strobe" },
      { value: "Raw:3", label: "Macro (3)" },
      { value: "Raw:4", label: "Macro (4)" },
      { value: "Raw:5", label: "Raw:5" },
    ]);
    expect(channelName(rig(), 9, "Raw:2")).toBe("Raw:2");
    expect(routeOptions(rig(), 9)).toEqual([]);
  });

  // @req FR-714, FR-410, FR-427
  it("name the channel entries of the target picker", () => {
    const flat = pickerEntries(rig()).find((e) => e.key === "channel:1.2");
    expect(flat?.label).toBe("Par 1 · Strobe");
    expect(flat?.link).toEqual({ type: "Channel", universe: 1, channel: 2 });

    const nodes = buildTree(rig())[0]?.nodes.find((n) => n.key === "group:Front");
    const channel = nodes?.children
      .find((n) => n.key === "fixture:1")
      ?.children.find((n) => n.key === "channel:1.2");
    expect(channel?.label).toBe("Par 1 · Strobe");
    expect(channel?.detail).toBe("1.2 · Strobe");
  });

  // @req FR-714, FR-467, FR-474
  it("say what a chain device acts on", () => {
    const device = {
      id: 1,
      name: "Sine",
      modulations: [],
      acts_on: [
        { type: "GroupChannel", channel: "Raw(2)" },
        { type: "Channel", fixture: 1, attribute: "Raw:3" },
      ],
    } as unknown as Device;
    const chain = { devices: [device], macros: [] };
    expect(describe(device, chain, rig(), "Front")).toBe("Strobe, Macro (3) of Par 1");
  });

  // @req FR-714, FR-436, FR-437
  it("fill the cells and details of the connection matrix", () => {
    const fader = (name: string, targets: Control["targets"]): Control =>
      ({ name, kind: "Fader", targets }) as Control;
    const layout = {
      name: "L",
      pages: [
        {
          name: "P",
          controls: [
            fader("One", [{ type: "Channel", universe: 1, channel: 2 }]),
            fader("Two", [{ type: "GroupChannel", group: "Front", channel: "Raw(2)" }]),
          ],
        },
      ],
    } as State["layouts"][number];
    const matrix = matrixRows(layout, rig(), "all");
    expect(matrix.rows.map((r) => matrixCell(r, 1))).toEqual([
      { kind: "text", text: "Strobe", chip: "Raw" },
      { kind: "text", text: "Strobe", chip: "Group channel" },
    ]);
    expect(fixtureDetail(matrix, 1).map((d) => d.channels[0]?.function)).toEqual([
      "Strobe",
      "Strobe",
    ]);
  });
});
