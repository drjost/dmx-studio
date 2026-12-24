<script lang="ts">
  // The bottom sheet of the phone (board Phone): a handle, a title with a line
  // of words, a close button. It ends above the masters bar and the tabs, so
  // that the masters stay in reach (FR-503).
  import type { Snippet } from "svelte";

  let {
    title,
    sub = "",
    onclose,
    children,
  }: { title: string; sub?: string; onclose: () => void; children: Snippet } = $props();

  const id = `phonesheet-${Math.random().toString(36).slice(2)}`;
</script>

<!-- @req FR-503 -->
<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="phonesheet" role="dialog" aria-modal="true" aria-labelledby={id}>
  <div class="handle"><span></span></div>
  <div class="head">
    <div class="titles">
      <strong {id}>{title}</strong>
      {#if sub}<span>{sub}</span>{/if}
    </div>
    <button type="button" class="close" aria-label="Close" onclick={onclose}>×</button>
  </div>
  <div class="body">
    {@render children()}
  </div>
</div>

<style>
  .phonesheet {
    position: fixed;
    left: var(--sheet-left, 0);
    right: var(--sheet-right, 0);
    bottom: var(--sheet-bottom, 0);
    z-index: 11;
    max-height: min(78dvh, calc(100dvh - var(--sheet-bottom, 0px) - 60px));
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    background: var(--surface);
    border-top: 1px solid var(--line-strong);
    border-radius: 16px 16px 0 0;
  }
  .handle {
    display: flex;
    justify-content: center;
    padding: 8px;
  }
  .handle span {
    width: 40px;
    height: 4px;
    border-radius: 2px;
    background: var(--line-strong);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 14px 8px;
  }
  .titles {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .titles strong {
    font-size: 16px;
  }
  .titles span {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .close {
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 20px;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
