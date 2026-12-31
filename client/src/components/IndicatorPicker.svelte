<script lang="ts">
  // The picker of the indicator of a fader (FR-904): the tree of the target
  // picker with the effect instances and their outputs. One click chooses a
  // source and closes it; the source does not become a target.
  import type { Indicator } from "../protocol/Indicator";
  import type { State } from "../protocol/State";
  import { indicatorTree, searchIndicators, type IndicatorNode } from "../lib/knobstripe";

  let {
    show,
    onpick,
    onclose,
  }: {
    show: State;
    onpick: (indicator: Indicator) => void;
    onclose: () => void;
  } = $props();

  let query = $state("");
  let open: Set<string> = $state(new Set());
  const sections = $derived(searchIndicators(indicatorTree(show), query));
  const searching = $derived(query.trim() !== "");

  function toggle(key: string) {
    const next = new Set(open);
    if (!next.delete(key)) next.add(key);
    open = next;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

{#snippet rows(nodes: IndicatorNode[], depth: number)}
  {#each nodes as node (node.key)}
    {const expanded = $derived(searching || open.has(node.key))}
    <li style:padding-left={`${depth * 20}px`}>
      {#if node.children.length > 0}
        <button
          type="button"
          class="plain twisty"
          aria-label={`${expanded ? "Close" : "Open"} ${node.label}`}
          aria-expanded={expanded}
          onclick={() => toggle(node.key)}
        >
          {expanded ? "▾" : "▸"}
        </button>
      {:else}
        <span class="twisty"></span>
      {/if}
      <button
        type="button"
        class="plain entry"
        onclick={() => (node.indicator ? onpick(node.indicator) : toggle(node.key))}
      >
        <span class="name">{node.label}</span>
        <small>{node.detail}</small>
      </button>
    </li>
    {#if expanded}{@render rows(node.children, depth + 1)}{/if}
  {/each}
{/snippet}

<div class="backdrop" role="presentation" onclick={onclose}></div>
<div
  class="picker"
  role="dialog"
  aria-modal="true"
  aria-label="Choose the source of the knob stripe"
>
  <header>
    <strong>Choose the source of the knob stripe</strong>
    <button type="button" class="plain" onclick={onclose} aria-label="Close">×</button>
  </header>
  <!-- svelte-ignore a11y_autofocus -->
  <input
    type="search"
    placeholder="Search groups, fixtures, channels, effects"
    aria-label="Search sources"
    bind:value={query}
    autofocus
  />
  <ul>
    {#each sections as section (section.title)}
      <li class="section">{section.title}</li>
      {@render rows(section.nodes, 0)}
    {:else}
      <li class="none">Nothing matches “{query}”.</li>
    {/each}
  </ul>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    z-index: 40;
  }
  .picker {
    position: fixed;
    z-index: 41;
    inset: 50% auto auto 50%;
    transform: translate(-50%, -50%);
    width: min(560px, calc(100vw - 2 * var(--pad)));
    height: min(640px, calc(100vh - 2 * max(var(--pad), var(--msg-h, 0px))));
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: 14px;
    box-shadow: 0 24px 60px var(--shadow);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  header button {
    width: 36px;
    min-height: 36px;
    padding: 0;
    font-size: 20px;
    color: var(--muted);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
  }
  li {
    display: flex;
    align-items: center;
    min-height: var(--control-h);
    padding-right: 10px;
  }
  .section {
    padding: 8px 10px 4px;
    min-height: 0;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .plain {
    border: 0;
    background: transparent;
  }
  .twisty {
    flex: none;
    width: 32px;
    padding: 0;
    color: var(--muted);
  }
  .entry {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    text-align: left;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  small {
    color: var(--muted);
    font-size: 11px;
    white-space: nowrap;
  }
  .none {
    justify-content: center;
    color: var(--muted);
  }
</style>
