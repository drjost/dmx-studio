<script lang="ts">
  // The scenes a Scene list control shows, in their order (FR-1138); none
  // chosen shows every scene.
  import type { State } from "../protocol/State";
  import { toggleListed, moveListed } from "../lib/scenes";

  let {
    show,
    chosen,
    onchange,
  }: { show: State; chosen: string[]; onchange: (scenes: string[]) => void } = $props();

  const rest = $derived(show.scenes.map((s) => s.name).filter((n) => !chosen.includes(n)));
</script>

<!-- @req FR-1138 -->
<div class="field" role="group" aria-label="Scenes of the list">
  <span>Scenes of the list (none ticked: all)</span>
  {#each chosen as name, i (name)}
    <div class="row">
      <label>
        <input type="checkbox" checked onchange={() => onchange(toggleListed(chosen, name))} />
        {name}
      </label>
      <button
        type="button"
        aria-label={`Move ${name} up`}
        disabled={i === 0}
        onclick={() => onchange(moveListed(chosen, i, -1))}
      >
        ↑
      </button>
    </div>
  {/each}
  {#each rest as name (name)}
    <div class="row">
      <label>
        <input type="checkbox" onchange={() => onchange(toggleListed(chosen, name))} />
        {name}
      </label>
    </div>
  {/each}
</div>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 4px;
  }
  label {
    flex-direction: row;
    align-items: center;
    gap: 4px;
  }
</style>
