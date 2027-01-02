<script lang="ts">
  // More on the phone (board Phone, FR-511, FR-526): a page that lists the
  // other views. Those without a phone layout open drawn wide: scroll sideways,
  // pinch to zoom.
  import { messages } from "../lib/messages.svelte";
  import { MORE_LIST, drawnWide } from "../lib/phone";
  import { moreTarget, type MoreItem } from "../lib/shell";

  import type { Snippet } from "svelte";
  let { open, children }: { children?: Snippet; open: (item: MoreItem) => void } = $props();
</script>

<section class="more" aria-label="More">
  {@render children?.()}
  <p class="intro">
    Views marked “wide” open in the wide layout: scroll sideways and pinch to zoom. They work best
    on a tablet or computer.
  </p>
  {#each MORE_LIST as m (m.item)}
    <button type="button" class="card" onclick={() => open(m.item)}>
      <span class="text">
        <span class="name">{m.name}</span>
        <span class="sub">{m.sub}</span>
      </span>
      {#if drawnWide(moreTarget(m.item).view)}<span class="wide">wide</span>{/if}
      <span class="chev" aria-hidden="true">›</span>
    </button>
  {/each}
  <!-- @req FR-1619: the history of the message bar, also while the bar is away. -->
  <button type="button" class="card" data-history onclick={() => messages.openHistory()}>
    <span class="text">
      <span class="name">Messages</span>
      <span class="sub">Earlier messages and what still holds</span>
    </span>
    <span class="chev" aria-hidden="true">›</span>
  </button>
</section>

<style>
  .more {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .intro {
    margin: 0;
    font-size: var(--fs-small);
    color: var(--muted);
    line-height: 1.4;
  }
  .card {
    flex-shrink: 0;
    min-height: 60px;
    justify-content: flex-start;
    gap: 12px;
    padding: 8px 14px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    text-align: left;
    white-space: normal;
  }
  .card:hover:not(:disabled) {
    border-color: var(--line-strong);
  }
  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: 15px;
    font-weight: 600;
  }
  .sub {
    font-size: var(--fs-small);
    font-weight: 400;
    color: var(--muted);
  }
  .wide {
    font-size: 11px;
    font-weight: 400;
    color: var(--faint);
  }
  .chev {
    color: var(--faint);
    font-weight: 400;
  }
</style>
