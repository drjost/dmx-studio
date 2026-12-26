<script lang="ts">
  // A dialog of the effect screens: closed with Escape, the backdrop or ✕.
  import type { Snippet } from "svelte";
  import "./effects.css";

  let {
    title,
    width = 480,
    close,
    children,
  }: { title: string; width?: number; close: () => void; children: Snippet } = $props();

  function focus(node: HTMLElement) {
    node.focus();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<div
  class="fx-shade"
  role="presentation"
  onpointerdown={(e) => e.target === e.currentTarget && close()}
>
  <div
    class="fx-dialog"
    style:width={`min(${width}px, 100%)`}
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
    {@attach focus}
  >
    <div class="fx-row">
      <h2 class="fx-grow">{title}</h2>
      <button type="button" class="fx-x" aria-label="Close" onclick={close}>✕</button>
    </div>
    {@render children()}
  </div>
</div>
