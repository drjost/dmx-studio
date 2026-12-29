<script lang="ts">
  // Signal flow: every output channel with its sources, mix rule, processing,
  // masters and DMX output, by fixture or by control (ADR-0060, ADR-0124), and
  // the connection matrix (ADR-0137). Each sub-view draws the view bar with
  // the switch between the three (ADR-0126). A standalone screen for the shell's screen slot (ADR-0063).
  import { untrack } from "svelte";
  import SignalFlowByControl from "./SignalFlowByControl.svelte";
  import SignalFlowByFixture from "./SignalFlowByFixture.svelte";
  import SignalFlowConnections from "./SignalFlowConnections.svelte";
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
    start,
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
    /** The sub-view a link asks for (FR-1276). */
    start?: "connections";
    open?: OpenView;
    /** How side panels open (FR-502). */
    panels?: "sheet" | "drawer" | "side";
  } = $props();

  type SubView = "fixture" | "control" | "connections";
  const subView = (id: string | null | undefined): SubView =>
    id === "control" || id === "connections" ? id : "fixture";
  // @req FR-1082, FR-1276: the sub-view a link asks for, else the one shown
  // last; a link to a fixture shows By fixture.
  let by: SubView = $state(
    untrack(() => start ?? (initial === null ? subView(storedTab("Signal flow")) : "fixture")),
  );
  if (untrack(() => start))
    storeTab(
      "Signal flow",
      untrack(() => by),
    );
  function pick(next: SubView) {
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
      // @req FR-1273
      { id: "connections", label: "Connections" },
    ],
    chosen: by,
    onPick: (id) => pick(subView(id)),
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
  {:else if by === "connections"}
    <!-- @req FR-1275, FR-1277: no Mix defaults; on the phone the details open as a drawer. -->
    <SignalFlowConnections
      {show}
      {send}
      {report}
      {connected}
      {tabs}
      {phone}
      panels={phone ? "drawer" : panels}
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
