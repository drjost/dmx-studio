<script lang="ts">
  // A side panel: bottom sheet on the phone, drawer over the workspace below
  // 1280 px, beside the workspace from 1280 px (FR-502). Later steps use it
  // for the macros and the Link panel.
  import type { Snippet } from "svelte";

  let {
    title,
    mode,
    edge = "right",
    full = false,
    onclose,
    children,
  }: {
    title: string;
    mode: "sheet" | "drawer" | "side";
    /** The edge a drawer opens from. */
    edge?: "left" | "right";
    /** A wider panel whose content fills it to the bottom and scrolls itself (Palettes). */
    full?: boolean;
    onclose: () => void;
    children: Snippet;
  } = $props();

  const id = `panel-${Math.random().toString(36).slice(2)}`;
</script>

<!-- @req FR-502 -->
{#if mode !== "side"}
  <div class="backdrop" role="presentation" onclick={onclose}></div>
{/if}
<div
  class={["sheet", mode, { left: mode === "drawer" && edge === "left", full }]}
  role="dialog"
  aria-modal={mode !== "side"}
  aria-labelledby={id}
>
  <div class="heading">
    <h2 {id}>{title}</h2>
    <button type="button" onclick={onclose}>Close</button>
  </div>
  {@render children()}
</div>

<style>
  /* A wider panel that fills its place from top to bottom (prototype palettes). */
  .full {
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: hidden;
  }
  .full.drawer {
    width: min(470px, 90vw);
  }
  .full .heading {
    margin: 0;
    padding: 14px 16px;
    border-bottom: 1px solid var(--line);
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
    margin-bottom: var(--gap);
  }
  .heading h2 {
    margin: 0;
  }
</style>
