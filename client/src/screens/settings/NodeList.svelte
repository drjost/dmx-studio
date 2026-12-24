<script lang="ts">
  // The node list (US-034, US-035): found and added nodes with their outputs
  // and reachability, new nodes to confirm, a node added by its address.
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { NodeList } from "../../protocol/NodeList";
  import { artNetLabel } from "../../lib/artnet";
  import { addNodeMessage, confirmNodeMessage, nodeStatus } from "../../lib/nodes";

  let { nodes, send }: { nodes: NodeList | undefined; send: (message: ClientMessage) => void } =
    $props();

  let address = $state("");

  // @req FR-086
  function add(event: SubmitEvent) {
    event.preventDefault();
    if (address.trim() === "") return;
    send(addNodeMessage(address));
    address = "";
  }
</script>

<section aria-labelledby="nodes-title">
  <h2 id="nodes-title">Nodes</h2>
  {#if nodes === undefined}
    <p class="hint">This server has no node list.</p>
  {:else}
    {#if !nodes.ping_available}
      <!-- @req FR-087 -->
      <p class="hint">
        Ping is not available: a node counts as reachable while it answers ArtPoll.
      </p>
    {/if}
    {#if nodes.nodes.length === 0}
      <p class="empty">No node found yet. Nodes that answer ArtPoll appear by themselves.</p>
    {:else}
      <!-- @req FR-085, FR-087, FR-088 -->
      <ul class="list nodes">
        {#each nodes.nodes as node (JSON.stringify(node.id))}
          <li class={{ unreachable: !node.reachable }}>
            <span class={["dot", { on: node.reachable }]} aria-hidden="true"></span>
            <span class="name">
              <strong>{node.name || node.address}</strong>
              <span class="meta">
                {node.address}
                {#if node.port_addresses.length > 0}
                  · outputs {node.port_addresses.map(artNetLabel).join(", ")}
                {/if}
              </span>
            </span>
            <span class="status">{nodeStatus(node, nodes.ping_available)}</span>
            {#if node.new}
              <span class="badge">New</span>
              <button type="button" onclick={() => send(confirmNodeMessage(node.id))}>
                Confirm
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    <form class="add" onsubmit={add}>
      <label>
        Add a node by its address
        <input bind:value={address} placeholder="192.168.1.60" inputmode="decimal" required />
      </label>
      <button type="submit">Add node</button>
    </form>
  {/if}
</section>

<style>
  .nodes li {
    gap: var(--pad);
    min-height: var(--row-h);
  }
  .name {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .meta,
  .status {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .unreachable .status {
    color: var(--danger);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--danger-line);
    flex: none;
  }
  .dot.on {
    background: var(--ok-line);
  }
  .badge {
    padding: 1px 6px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    color: var(--accent);
    font-size: var(--fs-label);
    font-weight: 600;
  }
  .add {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--gap);
    margin-top: var(--gap);
  }
  .add label {
    flex: 1 1 12rem;
  }
</style>
