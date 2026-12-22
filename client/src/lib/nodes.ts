// Node list and routing from it (US-034 to US-036).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Node } from "../protocol/Node";
import type { NodeId } from "../protocol/NodeId";
import type { NodeList } from "../protocol/NodeList";

/** The message that adds a node by its address. */
export function addNodeMessage(address: string): ClientMessage {
  throw new Error(`not implemented yet: ${address}`);
}

/** The message that confirms a newly found node. */
export function confirmNodeMessage(id: NodeId): ClientMessage {
  throw new Error(`not implemented yet: ${JSON.stringify(id)}`);
}

/** The message that sends `universe` to one output of a listed node. */
export function routeToNode(universe: number, node: Node, portAddress: number): ClientMessage {
  throw new Error(`not implemented yet: ${universe} ${node.address} ${portAddress}`);
}

/** How a node is shown: reachable with its round-trip time, or unreachable. */
export function nodeStatus(node: Node, pingAvailable: boolean): string {
  throw new Error(`not implemented yet: ${node.address} ${pingAvailable}`);
}

/** The warning shown at a universe, or `null` if its route has a matching node. */
export function warningText(list: NodeList, universe: number): string | null {
  throw new Error(`not implemented yet: ${list.nodes.length} ${universe}`);
}
