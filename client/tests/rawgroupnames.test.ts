// Group channels of raw channels show the name from the fixture definition
// (FR-714); links still use the stored name.
import { describe, expect, it } from "vitest";
import { groupStrips, parseFilter } from "../src/lib/channelsview";
import { groupChannelLabel, offeredLabel } from "../src/lib/mixing";
import { buildTree, pickerEntries } from "../src/lib/targetpicker";
import type { GroupChannelState } from "../src/protocol/GroupChannelState";
import type { State } from "../src/protocol/State";
import { fixture, show } from "./fixtures/show";

const strobe: GroupChannelState = {
  name: "Raw(2)",
  label: "Strobe",
  kind: "Automatic",
  changed: false,
  attribute: "Raw:2",
  routes: [{ fixture: 1, attribute: "Raw:2", scale: 100, invert: false }],
  processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
};

function rig(): State {
  return show({
    fixtures: [fixture(1, "Strobe par 1", ["Intensity", "Raw:2", "Red"], 1)],
    groups: [{ name: "Front", fixtures: [1] }],
    group_channels: [
      {
        group: "Front",
        channels: [strobe],
        offered: [{ attribute: "Raw:3", label: "Macro", fixtures: 1, of: 2 }],
      },
    ],
  });
}

describe("group channels of raw channels", () => {
  // @req FR-714
  it("show the name from the fixture definition and fall back to the stored name", () => {
    expect(groupChannelLabel(strobe)).toBe("Strobe");
    expect(groupChannelLabel({ ...strobe, name: "Red", label: undefined })).toBe("Red");
    expect(groupChannelLabel(rig(), "Front", "Raw(2)")).toBe("Strobe");
    expect(groupChannelLabel(rig(), "Front", "Gone")).toBe("Gone");
  });

  // @req FR-714, FR-352
  it("are offered under the same name", () => {
    expect(offeredLabel({ attribute: "Raw:3", label: "Macro", fixtures: 1, of: 2 })).toBe(
      "Macro · 1 of 2",
    );
  });

  // @req FR-714, FR-410, FR-427
  it("are listed in the target picker by that name and linked by the stored name", () => {
    const entry = pickerEntries(rig()).find((e) => e.key === "groupchannel:Front/Raw(2)");
    expect(entry?.label).toBe("Front · Strobe");
    expect(entry?.link).toEqual({ type: "GroupChannel", group: "Front", channel: "Raw(2)" });

    const front = buildTree(rig())[0]?.nodes.find((n) => n.key === "group:Front");
    const node = front?.children.find((n) => n.key === "groupchannel:Front/Raw(2)");
    expect(node?.label).toBe("Front · Strobe");
    expect(node?.link).toEqual({ type: "GroupChannel", group: "Front", channel: "Raw(2)" });
  });

  // @req FR-714, FR-345
  it("are labelled by that name in the group strips of the Channels page", () => {
    const strip = groupStrips(rig(), 1, parseFilter(""))[0];
    expect(strip?.channels[0]).toMatchObject({ name: "Raw(2)", label: "Strobe" });
  });
});
