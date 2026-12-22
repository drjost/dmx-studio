import { describe, expect, it } from "vitest";
import { assignMessage, describeRoute, formFor, universesToShow } from "../src/lib/settings";

describe("formFor", () => {
  // @req FR-044, FR-048
  it("fills the form from the current route", () => {
    expect(
      formFor(3, { protocol: "ArtNet", target: "192.168.1.50", port_address: 7 }),
    ).toMatchObject({ protocol: "ArtNet", target: "192.168.1.50", portAddress: 7 });
    expect(
      formFor(3, { protocol: "Sacn", universe: 9, priority: 120, target: null }),
    ).toMatchObject({ protocol: "Sacn", target: "", sacnUniverse: 9, priority: 120 });
  });

  // @req FR-044
  it("suggests numbers for an unassigned universe", () => {
    expect(formFor(3, null)).toEqual({
      protocol: "none",
      target: "",
      portAddress: 2,
      sacnUniverse: 3,
      priority: 100,
    });
  });
});

describe("assignMessage", () => {
  const form = { target: " 10.0.0.5 ", portAddress: 4, sacnUniverse: 6, priority: 150 };

  // @req US-021, FR-044
  it("builds the message for each protocol", () => {
    expect(assignMessage(2, { ...form, protocol: "ArtNet" })).toEqual({
      type: "Assign",
      universe: 2,
      route: { protocol: "ArtNet", target: "10.0.0.5", port_address: 4 },
    });
    expect(assignMessage(2, { ...form, protocol: "Sacn" })).toEqual({
      type: "Assign",
      universe: 2,
      route: { protocol: "Sacn", universe: 6, priority: 150, target: "10.0.0.5" },
    });
    expect(assignMessage(2, { ...form, protocol: "none" })).toEqual({
      type: "Assign",
      universe: 2,
      route: null,
    });
  });

  // @req FR-044
  it("sends sACN to multicast without a target", () => {
    const message = assignMessage(1, { ...form, protocol: "Sacn", target: "  " });
    expect(message).toMatchObject({ route: { target: null } });
  });
});

describe("describeRoute", () => {
  // @req FR-048
  it("says where a universe goes", () => {
    expect(describeRoute({ protocol: "ArtNet", target: "10.0.0.5", port_address: 4 })).toBe(
      "Art-Net universe 4 to 10.0.0.5",
    );
    expect(describeRoute({ protocol: "Sacn", universe: 6, priority: 150, target: null })).toBe(
      "sACN universe 6, priority 150, multicast",
    );
    expect(
      describeRoute({ protocol: "Sacn", universe: 6, priority: 100, target: "10.0.0.9" }),
    ).toBe("sACN universe 6, priority 100, to 10.0.0.9");
    expect(describeRoute(null)).toBe("not sent");
  });
});

describe("universesToShow", () => {
  // @req FR-044
  it("lists universes 1 to 4 and every other universe in use", () => {
    expect(universesToShow([{ universe: 7, route: null, values: [], set_channels: [] }])).toEqual([
      1, 2, 3, 4, 7,
    ]);
    expect(universesToShow([])).toEqual([1, 2, 3, 4]);
  });
});
