<script lang="ts">
  // The master device, its timeout and the fallback of the DMX nodes
  // (US-031, US-032, US-033; ADR-0051).
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import {
    MASTER_TIMEOUT_MAX_S,
    MASTER_TIMEOUT_MIN_S,
    masterTimeoutLabel,
    masterTimeoutMessage,
    masterView,
    prepareNodesMessage,
    type MasterStatus,
  } from "./lib/master";

  let {
    show,
    send,
    status,
    previous,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    status: MasterStatus | undefined;
    previous: MasterStatus | null;
  } = $props();

  const view = $derived(status ? masterView(status, previous) : undefined);
  let error = $state("");
  let seconds = $state(30);

  // @req FR-078
  function setMasterTimeout(value: number | null) {
    const result = masterTimeoutMessage(value);
    if ("error" in result) {
      error = result.error;
    } else {
      error = "";
      send(result.message);
    }
  }

  // @req FR-081
  function prepare(active: boolean) {
    const result = prepareNodesMessage(show.fallback, active);
    if ("error" in result) {
      error = result.error;
    } else {
      error = "";
      send(result.message);
    }
  }
</script>

<section>
  <!-- @req FR-073, FR-074 -->
  <div class="heading">
    <h2>Master device</h2>
    {#if view?.takeOver}
      <button type="button" class="primary" onclick={() => send(view!.takeOver!)}>
        Make this the master device
      </button>
    {/if}
  </div>
  <p class="hint">{view ? view.label : "Connecting…"}</p>
  <!-- @req FR-078, FR-082 -->
  <form
    onsubmit={(e) => {
      e.preventDefault();
      setMasterTimeout(seconds);
    }}
  >
    <span class="current">Master timeout: {masterTimeoutLabel(show.master_timeout_s)}</span>
    <label class="number">
      Seconds
      <input
        type="number"
        min={MASTER_TIMEOUT_MIN_S}
        max={MASTER_TIMEOUT_MAX_S}
        step="1"
        bind:value={seconds}
        required
      />
    </label>
    <button type="submit">Set</button>
    <button
      type="button"
      onclick={() => setMasterTimeout(null)}
      disabled={show.master_timeout_s === null}
    >
      Off
    </button>
  </form>
  <p class="hint">
    When the master device has no connection for this time, the lights change to the fallback look.
  </p>
  <!-- @req FR-081 -->
  <div class="heading">
    <span>DMX nodes</span>
    <button
      type="button"
      class={["switch", { off: !show.preparing_nodes }]}
      aria-pressed={show.preparing_nodes}
      onclick={() => prepare(!show.preparing_nodes)}
    >
      {show.preparing_nodes ? "End preparing" : "Prepare the nodes"}
    </button>
  </div>
  <p class="hint">
    Sends the fallback look ({show.fallback ?? "none chosen"}) so that the nodes can record it as
    the look they show when the signal stops.
  </p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--pad);
    margin-top: var(--gap);
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
    width: 100%;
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
    color: var(--white);
  }
  .number input {
    width: 5.5rem;
  }
  .current {
    width: 100%;
  }
  .hint {
    width: 100%;
  }
</style>
