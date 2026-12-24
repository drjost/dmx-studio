// Node list and routing from it (US-034 to US-036).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Node } from "../protocol/Node";
import type { NodeId } from "../protocol/NodeId";
import type { NodeList } from "../protocol/NodeList";
import { artNetLabel } from "./artnet";

/** The message that adds a node by its address. */
// @req FR-086
export function addNodeMessage(address: string): ClientMessage {
  return { type: "AddNode", address: address.trim() };
}

/** The message that confirms a newly found node. */
// @req FR-088
export function confirmNodeMessage(id: NodeId): ClientMessage {
  return { type: "ConfirmNode", id };
}

/** The message that sends `universe` to one output of a listed node. */
// @req FR-089
export function routeToNode(universe: number, node: Node, portAddress: number): ClientMessage {
  return {
    type: "Assign",
    universe,
    route: { protocol: "ArtNet", target: node.address, port_address: portAddress },
  };
}

/** One output of a listed node to choose for a universe. */
export interface NodeOutput {
  node: Node;
  portAddress: number;
  label: string;
}

/** Every output of the listed nodes, in list order (FR-089). */
// @req FR-089
export function nodeOutputs(list: NodeList | undefined): NodeOutput[] {
  return (list?.nodes ?? []).flatMap((node) =>
    node.port_addresses.map((portAddress) => ({
      node,
      portAddress,
      label: `${node.name || node.address}, Art-Net universe ${artNetLabel(portAddress)}`,
    })),
  );
}

/** How a node is shown: reachable with its round-trip time, or unreachable. */
// @req FR-087
export function nodeStatus(node: Node, pingAvailable: boolean): string {
  if (!node.reachable) return "unreachable";
  if (!pingAvailable || node.round_trip_ms === null) return "reachable (ping not available)";
  return `reachable, ${Math.round(node.round_trip_ms)} ms`;
}

/** The warning shown at a universe, or `null` if its route has a matching node. */
// @req FR-090
export function warningText(list: NodeList | undefined, universe: number): string | null {
  const warning = list?.warnings.find((w) => w.universe === universe)?.warning;
  if (warning === "NoReachableNode") return "No reachable node at the target address";
  if (warning === "PortAddressNotOutput") {
    return "The node at the target address does not output this Art-Net universe";
  }
  return null;
}
