<script lang="ts">
  // Effects on the phone: the instances and definitions as cards, read only;
  // the editor needs a wider screen (FR-823 follows).
  import { instancesOf, typeText } from "../lib/effects";
  import type { ScreenContext } from "../screens/context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const definitions = $derived(ctx.show.effects?.definitions ?? []);
</script>

<!-- @req FR-808, FR-813 -->
<div class="list" aria-label="Effects">
  <p class="intro">Effects are edited on a tablet or computer.</p>
  {#each definitions as d (d.name)}
    {const used = $derived(instancesOf(ctx.show, d.name))}
    <section class="card">
      <h2>{d.name}</h2>
      <p>
        In: {d.inputs.map((i) => `${i.name} (${typeText(i.kind)})`).join(", ") || "none"}
      </p>
      <p>
        {d.steps?.length ?? 0} steps · publishes
        {d.outputs
          .filter((o) => o.lane !== null)
          .map((o) => o.name)
          .join(", ") || "nothing"}
      </p>
      {#each used as u (u.name)}
        <div class="instance">
          <span class="name">
            {u.name}
            {#if u.warn}<span class="warn">⚠ {u.warn} unset</span>{/if}
            {#if u.running}<span class="running">running</span>{/if}
          </span>
          <span>{u.group}: {u.inputs}</span>
          <span>{u.outputs}</span>
        </div>
      {:else}
        <p>No instance.</p>
      {/each}
    </section>
  {:else}
    <p class="intro">No effect yet.</p>
  {/each}
</div>

<style>
  .list {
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
  }
  .card {
    flex-shrink: 0;
    padding: 12px 14px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  h2 {
    margin: 0 0 4px;
  }
  .card p {
    margin: 0 0 4px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .instance {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 6px;
    padding: 8px 10px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .name {
    font-size: var(--fs);
    font-weight: 600;
    color: var(--text);
  }
  .warn {
    color: var(--warn-text);
    font-size: var(--fs-small);
  }
  .running {
    color: var(--ok);
    font-size: var(--fs-small);
  }
</style>
