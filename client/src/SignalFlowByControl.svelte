<script lang="ts">
  // Placeholder of the Signal flow view By control (FR-1025 to FR-1030),
  // which is built separately and replaces the contents of this file. The
  // props are those the header view switch of SignalFlow.svelte passes.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { State } from "./protocol/State";
  import type { OpenView } from "./screens/context";

  let {}: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
    phone?: boolean;
    open?: OpenView;
  } = $props();
</script>

<p class="empty">The view By control follows.</p>
