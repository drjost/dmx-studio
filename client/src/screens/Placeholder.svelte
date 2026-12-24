<script lang="ts">
  // A clearly marked place for a screen that a later step builds (Q-277).
  let { title, text }: { title: string; text: string } = $props();
</script>

<section class="placeholder" aria-label={title}>
  <span class="tag">Coming</span>
  <h2>{title}</h2>
  <p>{text}</p>
</section>

<style>
  .placeholder {
    max-width: 40rem;
    padding: var(--pad);
    border: 1px dashed var(--control-line);
    border-radius: var(--radius);
  }
  .tag {
    display: inline-block;
    margin-bottom: var(--gap);
    padding: 2px 6px;
    border-radius: var(--radius);
    background: var(--accent-bg);
    color: var(--accent);
    font-size: var(--fs-label);
    font-weight: 600;
    text-transform: uppercase;
  }
  p {
    color: var(--muted);
  }
</style>
