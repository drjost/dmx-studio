<script lang="ts">
  // The target picker (FR-410): a modal tree of groups, fixtures and their
  // channels with search and multi-select; entries a chosen target already
  // covers are greyed. Reusable: the linking screens (FR-414 to FR-439) use
  // it too. It changes nothing until the operator chooses Apply.
  import type { Link } from "../protocol/Link";
  import type { State } from "../protocol/State";
  import {
    isCovered,
    linkKey,
    pickerEntries,
    searchEntries,
    toggleTarget,
  } from "../lib/targetpicker";

  let {
    show,
    chosen,
    title = "Choose targets",
    onapply,
    onclose,
  }: {
    show: State;
    /** The targets chosen when the picker opens. */
    chosen: Link[];
    title?: string;
    onapply: (links: Link[]) => void;
    onclose: () => void;
  } = $props();

  // A working copy; the caller's list changes only on Apply.
  // svelte-ignore state_referenced_locally
  let picked: Link[] = $state([...chosen]);
  let query = $state("");
  const entries = $derived(searchEntries(pickerEntries(show), query));
  const keys = $derived(new Set(picked.map(linkKey)));

  function key(event: KeyboardEvent) {
    if (event.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={key} />

<div class="backdrop" role="presentation" onclick={onclose}></div>
<div class="picker" role="dialog" aria-modal="true" aria-label={title}>
  <header>
    <strong>{title}</strong>
    <button type="button" class="plain" onclick={onclose} aria-label="Close">✕</button>
  </header>
  <!-- svelte-ignore a11y_autofocus -->
  <input
    type="search"
    placeholder="Search groups, fixtures, addresses"
    aria-label="Search targets"
    bind:value={query}
    autofocus
  />
  <ul class="tree">
    {#each entries as entry, i (entry.key)}
      {#if i === 0 || entries[i - 1]?.section !== entry.section}
        <li class="section">{entry.section}</li>
      {/if}
      <li class={["entry", { child: entry.depth > 0, covered: isCovered(entry, picked, show) }]}>
        <label>
          <input
            type="checkbox"
            checked={keys.has(entry.key)}
            disabled={isCovered(entry, picked, show)}
            onchange={() => (picked = toggleTarget(picked, entry.link))}
          />
          <span class="name">{entry.label}</span>
          <small>{isCovered(entry, picked, show) ? "covered" : entry.detail}</small>
        </label>
      </li>
    {:else}
      <li class="none">Nothing matches “{query}”.</li>
    {/each}
  </ul>
  <footer>
    <span>{picked.length} chosen</span>
    <button type="button" onclick={onclose}>Cancel</button>
    <button type="button" class="primary" onclick={() => onapply(picked)}>Apply</button>
  </footer>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 55%);
    z-index: 40;
  }
  .picker {
    position: fixed;
    z-index: 41;
    inset: 8vh auto auto 50%;
    transform: translateX(-50%);
    width: min(480px, calc(100vw - 2 * var(--pad)));
    max-height: 84vh;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: var(--pad);
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  header strong,
  footer span {
    flex: 1;
  }
  footer span {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .tree {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    flex: 1;
  }
  .section {
    padding: 8px 0 2px;
    font-size: var(--fs-label);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .entry label {
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-height: var(--row-h);
    cursor: pointer;
  }
  .entry.child label {
    padding-left: 24px;
  }
  .entry.covered label {
    color: var(--muted);
    opacity: 0.6;
    cursor: default;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    color: var(--muted);
    font-size: var(--fs-label);
    font-variant-numeric: tabular-nums;
  }
  .none {
    color: var(--muted);
    padding: var(--pad) 0;
  }
</style>
