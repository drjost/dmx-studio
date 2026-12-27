<script lang="ts">
  // The short list at "+ Add step": a search and the step names by group.
  // @req FR-1000
  import { STEPS } from "../lib/effects";
  import type { StepKind } from "../protocol/StepKind";
  import "./effects.css";

  let {
    add,
    full,
    library,
  }: { add: (kind: StepKind) => void; full: boolean; library: () => void } = $props();

  let search = $state("");
  const kinds = Object.keys(STEPS) as StepKind[];
  const found = (group: string) =>
    kinds.filter(
      (k) =>
        STEPS[k].group === group && STEPS[k].title.toLowerCase().includes(search.toLowerCase()),
    );

  function focus(node: HTMLElement) {
    node.focus();
  }
</script>

<div class="fx-menu list" role="dialog" aria-label="Add step">
  <input
    class="fx-field"
    placeholder="Search steps"
    aria-label="Search steps"
    bind:value={search}
    {@attach focus}
  />
  {#if full}<p>This effect has its 16 steps; remove one to add another.</p>{/if}
  <div class="names">
    {#each ["Make", "Change", "Distribute", "Time", "Script"] as group (group)}
      {const names = $derived(found(group))}
      {#if names.length}
        <div class="fx-mh">{group}</div>
        {#each names as kind (kind)}
          <button type="button" class="fx-mi" disabled={full} onclick={() => add(kind)}>
            {STEPS[kind].title}{kind === "Script" ? " (formulas)" : ""}
          </button>
        {/each}
      {/if}
    {:else}
      <p>No step</p>
    {/each}
  </div>
  <button type="button" class="fx-mi link" onclick={library}>Step library…</button>
</div>

<style>
  .list {
    right: 0;
    top: 34px;
    width: 220px;
    font-weight: 400;
  }
  .names {
    display: flex;
    flex-direction: column;
    max-height: min(60vh, 520px);
    overflow-y: auto;
  }
  .names .fx-mi {
    flex: none;
    min-height: 26px;
  }
  p {
    margin: 0;
    padding: 4px 8px;
    font-size: 12px;
    color: var(--muted);
  }
  .link {
    border-top: 1px solid var(--line);
    border-radius: 0;
    color: var(--accent-text);
  }
</style>
