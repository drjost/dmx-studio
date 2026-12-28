<script lang="ts">
  import { addressText } from "./lib/format";
  // The locate bar (US-093): the located fixtures with their patch, and
  // Previous, Next and End; shown on every device while locate is active.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { locatedFixtures } from "./lib/show";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  const located = $derived(locatedFixtures(show));
</script>

<!-- @req FR-215, FR-216, FR-217 -->
{#if located.length > 0}
  <div class="locate" role="status" aria-label="Locate">
    <ul>
      {#each located as f (`${f.universe}.${f.address}.${f.name}`)}
        <li>
          <strong>{f.name}</strong>
          <small>{f.type_name} · {f.mode} · {addressText(f.universe, f.address)}</small>
        </li>
      {/each}
    </ul>
    <div class="actions">
      <button type="button" onclick={() => send({ type: "LocatePrevious" })}>Previous</button>
      <button type="button" onclick={() => send({ type: "LocateNext" })}>Next</button>
      <button type="button" class="primary" onclick={() => send({ type: "EndLocate" })}>
        End locate
      </button>
    </div>
  </div>
{/if}

<style>
  .locate {
    flex-shrink: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 16px;
    background: var(--warn-bg);
    border-bottom: 1px solid var(--warn);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    gap: 0 8px;
    align-items: baseline;
  }
  small {
    color: var(--label);
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  /* @req NFR-020 */
  button {
    min-height: 44px;
  }
</style>
