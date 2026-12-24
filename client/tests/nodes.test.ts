import { describe, expect, it } from "vitest";
import {
  addNodeMessage,
  confirmNodeMessage,
  nodeOutputs,
  nodeStatus,
  routeToNode,
  warningText,
} from "../src/lib/nodes";
import type { Node } from "../src/protocol/Node";
import type { NodeList } from "../src/protocol/NodeList";

const stageLeft: Node = {
  id: { kind: "ArtNet", mac: "02:00:00:00:00:50", bind_index: 1 },
  name: "Stage left",
  address: "192.168.1.50",
  port_addresses: [0, 1],
  reachable: true,
  round_trip_ms: 4.2,
  new: false,
};

function list(warnings: NodeList["warnings"]): NodeList {
  return { nodes: [stageLeft], warnings, ping_available: true };
}

describe("node messages", () => {
  // @req US-035, FR-086
  it("adds a node by its address", () => {
    expect(addNodeMessage(" 192.168.1.60 ")).toEqual({
      type: "AddNode",
      address: "192.168.1.60",
    });
  });

  // @req US-034, FR-088
  it("confirms a new node by its id", () => {
    expect(confirmNodeMessage(stageLeft.id)).toEqual({ type: "ConfirmNode", id: stageLeft.id });
  });
});

describe("routeToNode", () => {
  // @req US-036, FR-089
  it("sends the universe to the address and Port-Address of the chosen output", () => {
    expect(routeToNode(2, stageLeft, 1)).toEqual({
      type: "Assign",
      universe: 2,
      route: { protocol: "ArtNet", target: "192.168.1.50", port_address: 1 },
    });
  });
});

describe("nodeOutputs", () => {
  // @req US-036, FR-089
  it("offers every output of every listed node with its Art-Net universe", () => {
    const outputs = nodeOutputs(list([]));
    expect(outputs.map((o) => [o.node.address, o.portAddress])).toEqual([
      ["192.168.1.50", 0],
      ["192.168.1.50", 1],
    ]);
    expect(outputs[1]?.label).toBe("Stage left, Art-Net universe 1 (0:0:1)");
  });

  // @req FR-089
  it("offers nothing without a node list", () => {
    expect(nodeOutputs(undefined)).toEqual([]);
  });
});

describe("nodeStatus", () => {
  // @req US-035, FR-087
  it("shows a reachable node with its round-trip time in whole milliseconds", () => {
    expect(nodeStatus(stageLeft, true)).toBe("reachable, 4 ms");
  });

  // @req US-035, FR-087
  it("shows an unreachable node", () => {
    expect(nodeStatus({ ...stageLeft, reachable: false, round_trip_ms: null }, true)).toBe(
      "unreachable",
    );
  });

  // @req FR-087
  it("says that ping is not available where the system refuses it", () => {
    expect(nodeStatus({ ...stageLeft, round_trip_ms: null }, false)).toBe(
      "reachable (ping not available)",
    );
  });
});

describe("warningText", () => {
  // @req US-036, FR-090
  it("is empty for a universe whose route has a matching node", () => {
    expect(warningText(list([]), 2)).toBeNull();
  });

  // @req US-036, FR-090
  it("names a target address without a reachable node", () => {
    const text = warningText(list([{ universe: 1, warning: "NoReachableNode" }]), 1);
    expect(text).toMatch(/no reachable node/i);
  });

  // @req US-036, FR-090
  it("names a Port-Address that the node does not output", () => {
    const text = warningText(list([{ universe: 3, warning: "PortAddressNotOutput" }]), 3);
    expect(text).toMatch(/does not output/i);
  });
});
