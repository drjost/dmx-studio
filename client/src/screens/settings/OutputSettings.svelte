<script lang="ts">
  // Settings › Output: DMX output on or off (FR-136).
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();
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
  .switch {
    font-weight: 600;
    background: var(--ok-bg);
    border-color: var(--ok-line);
    color: var(--ok);
  }
  .switch.off {
    background: var(--line-strong);
    border-color: var(--muted);
    color: #fff;
  }
</style>
