<script lang="ts">
  // Signal flow: every output channel with its sources, mix rule, processing,
  // masters and DMX output, by fixture or by control (ADR-0060, ADR-0124).
  // The header switches between the two views. A standalone screen for the
  // shell's screen slot (ADR-0063).
  import SignalFlowByControl from "./SignalFlowByControl.svelte";
  import SignalFlowByFixture from "./SignalFlowByFixture.svelte";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { State } from "./protocol/State";
  import type { OpenView } from "./screens/context";
  import "./screens/board.css";

  let {
    show,
    send,
    report,
    connected,
    phone = false,
    initial = null,
    open,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
    phone?: boolean;
    /** The fixture to trace first, e.g. from a tile of a display (FR-910). */
    initial?: number | null;
    open?: OpenView;
  } = $props();

  let by: "fixture" | "control" = $state("fixture");
  // @req FR-1028: the fixture a link of By control asks for.
  let asked: number | null = $state(null);
</script>

<!-- @req FR-641, FR-1032 -->
<div class="board-root flow">
  <div class="titlebar">
    <div class="titles">
      <h1>Signal flow · by {by}</h1>
      {#if !phone && by === "fixture"}
        <span class="sub">
          Every fixture channel with its sources in priority order (drag to change) and its mix
          rule. Set by hand always wins. M mutes a fixture, S solos it.
        </span>
      {/if}
    </div>
    <div class="seg" role="tablist" aria-label="Trace by">
      <button
        type="button"
        role="tab"
        aria-selected={by === "fixture"}
        onclick={() => (by = "fixture")}
      >
        By fixture
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={by === "control"}
        onclick={() => (by = "control")}
      >
        By control
      </button>
    </div>
  </div>
  {#if by === "fixture"}
    <SignalFlowByFixture
      {show}
      {send}
      {report}
      {connected}
      {phone}
      initial={asked ?? initial}
      {open}
    />
  {:else}
    <SignalFlowByControl
      {show}
      {send}
      {report}
      {connected}
      {phone}
      {open}
      onopenfixture={(fixture) => {
        asked = fixture;
        by = "fixture";
      }}
    />
  {/if}
</div>

<style>
  .flow {
    flex-direction: column;
    min-height: 0;
  }
  .titlebar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 16px;
    padding: 14px 16px 4px;
  }
  .titles {
    flex: 1 1 300px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .titles h1 {
    font-size: 18px;
    font-weight: 600;
  }
  .sub {
    font-size: 12px;
    color: var(--b-muted);
  }
</style>
