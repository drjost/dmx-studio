<script lang="ts">
  // Settings › Output: DMX output on or off (FR-136), the frame rate
  // (FR-1180) and Sparse send (FR-1182).
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  // @req FR-1180
  const RATES = [25, 30, 40, 44];
</script>

<div class="heading">
  <h2>Output</h2>
  <!-- @req FR-136 -->
  <button
    type="button"
    class={["switch", { off: !show.output_enabled }]}
    aria-pressed={show.output_enabled}
    onclick={() => send({ type: "SetOutputEnabled", enabled: !show.output_enabled })}
  >
    DMX output {show.output_enabled ? "on" : "off"}
  </button>
</div>

<!-- @req FR-1180, FR-1182, FR-1202 -->
<div class="sending">
  <label>
    Frame rate
    <select
      value={String(show.frame_rate)}
      onchange={(e) => send({ type: "SetFrameRate", frame_rate: Number(e.currentTarget.value) })}
    >
      {#each RATES as rate (rate)}
        <option value={String(rate)}>{rate} frames per second</option>
      {/each}
    </select>
  </label>
  <button
    type="button"
    aria-pressed={show.sparse_send}
    onclick={() => send({ type: "SetSparseSend", on: !show.sparse_send })}
  >
    Sparse send {show.sparse_send ? "on" : "off"}
  </button>
</div>
<p class="hint">
  With Sparse send on, a universe whose values do not change is sent about once a second instead of
  in every frame.
</p>

<style>
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .heading h2 {
    margin: 0;
  }
  .sending {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: space-between;
    gap: var(--pad);
    margin-top: var(--pad);
  }
  .sending label {
    display: flex;
    flex-direction: column;
    gap: calc(var(--pad) / 2);
  }
  .switch {
    font-weight: 600;
    background: var(--ok-bg);
    border-color: var(--ok-line);
    color: var(--ok);
  }
  .switch.off {
    background: var(--danger-bg);
    border-color: var(--danger-line);
    color: var(--danger);
  }
</style>
