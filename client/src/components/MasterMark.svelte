<script lang="ts">
  // The master icon of the top bar and the phone header: on the master device
  // only; a click or tap opens Settings > Master device (US-804).
  let { master, onopen }: { master: boolean; onopen: () => void } = $props();

  const TITLE = "This device is the master device";
</script>

<!-- @req FR-1416, FR-1417 -->
{#if master}
  <button type="button" class="plain mark" title={TITLE} aria-label={TITLE} onclick={onopen}>
    <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M3 7l5 4 4-6 4 6 5-4-2 11H5zM5 20h14v2H5z"></path>
    </svg>
  </button>
{/if}

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--accent);
  }
</style>
