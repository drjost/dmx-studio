<script lang="ts">
  // The "M" that mutes a source and, lit, is its badge (FR-1284).
  let {
    name,
    muted,
    master = false,
    onclick,
  }: {
    name: string;
    muted: boolean;
    /** Whether the control is only a master, so that a mute stops its dimming. */
    master?: boolean;
    onclick: () => void;
  } = $props();
</script>

<!-- @req FR-1281, FR-1282, FR-1283, FR-1284, FR-1478 -->
<button
  type="button"
  class={["mute", { on: muted }]}
  aria-label={`Mute ${name}`}
  aria-pressed={muted}
  title={muted
    ? "Muted: press to unmute"
    : master
      ? "Mute this master: it no longer dims"
      : "Mute this source: it leaves the mix"}
  {onclick}
>
  M
</button>

<style>
  button {
    position: relative;
    flex: none;
    width: 24px;
    height: 22px;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 5px;
    background: var(--bg);
    color: var(--muted);
    font-size: 12px;
    font-weight: 800;
    line-height: 1;
  }
  button.on {
    border-color: var(--warn);
    background: var(--warn);
    color: var(--warn-ink);
  }
  /* @req NFR-020: a finger reaches beyond the small button. */
  @media (pointer: coarse) {
    button::after {
      content: "";
      position: absolute;
      inset: -9px;
    }
  }
</style>
