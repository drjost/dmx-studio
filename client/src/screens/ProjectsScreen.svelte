<script lang="ts">
  // Projects, from the show-name menu or from More (FR-526), without a view
  // bar (@req FR-1102).
  import Projects from "../Projects.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

<Projects show={ctx.show} projects={ctx.projects} send={ctx.send} />
