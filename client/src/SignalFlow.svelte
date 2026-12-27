<script lang="ts">
  // Signal flow: every output channel with its sources, mix rule, processing,
  // masters and DMX output, by fixture or by control (ADR-0060, ADR-0124).
  // Each sub-view draws the view bar with the switch between the two
  // (ADR-0126). A standalone screen for the shell's screen slot (ADR-0063).
  import { untrack } from "svelte";
  import SignalFlowByControl from "./SignalFlowByControl.svelte";
  import SignalFlowByFixture from "./SignalFlowByFixture.svelte";
  import type { PanelToggle, ViewTabs } from "./components/ViewBar.svelte";
  import { panelOpen, storePanel, storeTab, storedTab } from "./lib/viewbar";
  import Panel from "./screens/Panel.svelte";
  import MixDefaults from "./screens/settings/MixDefaults.svelte";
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
    panels = "drawer",
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
    phone?: boolean;
    /** The fixture to trace first, e.g. from a tile of a display (FR-910). */
    initial?: number | null;
    open?: OpenView;
    /** How side panels open (FR-502). */
    panels?: "sheet" | "drawer" | "side";
  } = $props();

  // @req FR-1082: the sub-view shown last; a link to a fixture shows By fixture.
  let by: "fixture" | "control" = $state(
    untrack(() => initial) === null && storedTab("Signal flow") === "control"
      ? "control"
      : "fixture",
  );
  function pick(next: "fixture" | "control") {
    by = next;
    storeTab("Signal flow", next);
  }
  // @req FR-1028: the fixture a link of By control asks for.
  let asked: number | null = $state(null);

  const tabs: ViewTabs = $derived({
    label: "Trace by",
    items: [
      { id: "fixture", label: "By fixture" },
      { id: "control", label: "By control" },
    ],
    chosen: by,
    onPick: (id) => pick(id === "control" ? "control" : "fixture"),
  });

  // @req FR-1087, FR-1098
  let beside = $state(panelOpen("Signal flow", "right", false));
  let drawer = $state(false);
  const mixShown = $derived(panels === "side" ? beside : drawer);
  function showMix(shown: boolean) {
    if (panels === "side") {
      beside = shown;
      storePanel("Signal flow", "right", shown);
    } else drawer = shown;
  }
  const right: PanelToggle[] = $derived([
    { label: "Mix defaults", pressed: mixShown, onToggle: () => showMix(!mixShown) },
  ]);
</script>

{#snippet mix()}
  {#if mixShown}
    <!-- @req FR-1098, FR-1037 -->
    <Panel title="Mix defaults" mode={panels} onclose={() => showMix(false)}>
      <MixDefaults {show} {send} heading={false} />
    </Panel>
  {/if}
{/snippet}

<!-- @req FR-1032, FR-1097, FR-1103 -->
<div class="board-root flow">
  {#if by === "fixture"}
    <SignalFlowByFixture
      {show}
      {send}
      {report}
      {connected}
      {phone}
      {tabs}
      {right}
      aside={mix}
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
      {tabs}
      {right}
      aside={mix}
      {open}
      onopenfixture={(fixture) => {
        asked = fixture;
        pick("fixture");
      }}
    />
  {/if}
</div>

<style>
  .flow {
    flex-direction: column;
    min-height: 0;
  }
</style>
