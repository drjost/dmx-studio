<script lang="ts">
  // Projects on the phone (US-681, ADR-0135): the list of the wide layout with
  // the actions of a project in a sheet.
  import Projects from "../Projects.svelte";
  import type { ScreenContext } from "../screens/context";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

<!-- @req FR-1201, FR-1205, FR-1206, FR-1207 -->
<div class="phonepage">
  <Projects show={ctx.show} projects={ctx.projects} send={ctx.send} phone />
</div>
