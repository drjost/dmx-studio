<script lang="ts">
  // Animations: today's animation editor until the device chain of a Session
  // column replaces it (ADR-0061, Q-277).
  import Animations from "../Animations.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

<!-- @req FR-016, FR-017, FR-019, FR-020, FR-043, FR-053, FR-106, FR-114, FR-115 -->
<Animations show={ctx.show} selection={ctx.selection} send={ctx.send} />
