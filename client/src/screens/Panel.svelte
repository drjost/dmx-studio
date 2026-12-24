<script lang="ts">
  // A side panel: bottom sheet on the phone, drawer over the workspace below
  // 1280 px, beside the workspace from 1280 px (FR-502). Later steps use it
  // for the macros and the Link panel.
  import type { Snippet } from "svelte";

  let {
    title,
    mode,
    edge = "right",
    onclose,
    children,
  }: {
    title: string;
    mode: "sheet" | "drawer" | "side";
    /** The edge a drawer opens from. */
    edge?: "left" | "right";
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
  class={["sheet", mode, { left: mode === "drawer" && edge === "left" }]}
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
