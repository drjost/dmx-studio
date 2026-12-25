<script lang="ts">
  // The mark of a control with more than one placement (FR-717): a link
  // symbol and their number.
  let { count }: { count: number } = $props();
</script>

{#if count > 1}
  <span class="mark" title={`Linked control, ${count} placements`}>
    <svg
      width="11"
      height="11"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2.5"
      aria-hidden="true"
    >
      <path
        d="M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1"
      ></path>
    </svg>
    {count}
    <span class="visually-hidden">placements of a linked control</span>
  </span>
{/if}

<style>
  .mark {
    position: absolute;
    top: 3px;
    right: 3px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 1px 4px;
    border-radius: 6px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    color: var(--muted);
    font-size: 10px;
    font-weight: 700;
    pointer-events: none;
  }
</style>
