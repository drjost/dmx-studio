<script lang="ts">
  // Effects on the phone: one card per instance with start, stop and the
  // inputs connected to fixed values; no definition editor (ADR-0090, the
  // cards of the Session phone screen).
  import {
    FLASH_WARNING,
    phoneCards,
    range,
    setFixedInput,
    valueText,
    type Card,
  } from "../lib/effects";
  import type { ScreenContext } from "../screens/context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const cards = $derived(phoneCards(ctx.show));
  const queued = (name: string) => ctx.show.queued_effects?.find((q) => q.name === name);
  const set = (card: Card, input: string, value: number) =>
    ctx.send({ type: "SetEffectInstance", instance: setFixedInput(card.instance, input, value) });
</script>

<!-- @req FR-808, FR-992 -->
<div class="list" aria-label="Effects">
  <p class="intro">Effects are edited on a tablet or computer.</p>
  <!-- @req NFR-072 -->
  {#each ctx.show.refused_effects ?? [] as message, i (i)}
    <p class="warn" role="alert">⚠ {message}</p>
  {/each}
  {#each cards as card (card.name)}
    {const waiting = $derived(queued(card.name))}
    <section class={["card", { running: card.running }]} aria-label={card.name}>
      <h2>{card.name}</h2>
      <p>
        {card.definition} on {card.group}
        {#if waiting}
          · {waiting.start ? "starts" : "stops"} on the beat
        {:else if card.running}
          · <span class="state">running</span>
        {/if}
        {#if card.warn}<span class="warn">⚠ {card.warn} unset</span>{/if}
      </p>
      <!-- @req FR-838 -->
      {#if card.flashing}
        <p class="warn" role="alert">⚠ {FLASH_WARNING}</p>
      {/if}
      <div class="buttons">
        <button
          type="button"
          aria-label={`Start ${card.name}`}
          onclick={() => ctx.send({ type: "LaunchEffect", name: card.name })}
        >
          Start
        </button>
        <button
          type="button"
          aria-label={`Stop ${card.name}`}
          onclick={() => ctx.send({ type: "ReleaseEffect", name: card.name })}
        >
          Stop
        </button>
      </div>
      {#each card.inputs as input (input.name)}
        {const limits = $derived(range(input.kind))}
        <label>
          <span>{input.name}<em>{valueText(input.kind, input.value)}</em></span>
          {#if input.kind.type === "Switch"}
            <input
              type="checkbox"
              checked={input.value > 0.5}
              onchange={(e) => set(card, input.name, e.currentTarget.checked ? 1 : 0)}
            />
          {:else}
            <input
              type="range"
              min={limits[0]}
              max={limits[1]}
              step={input.kind.type === "Number" || input.kind.type === "Time" ? 0.01 : 1}
              value={input.value}
              oninput={(e) => set(card, input.name, Number(e.currentTarget.value))}
            />
          {/if}
        </label>
      {/each}
    </section>
  {:else}
    <p class="intro">No effect instance yet.</p>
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
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  .card.running {
    border-color: var(--ok);
  }
  h2,
  p {
    margin: 0;
  }
  p {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .state {
    color: var(--ok);
  }
  .warn {
    color: var(--warn-text);
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
  .buttons button {
    flex: 1;
    min-height: 48px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  label span {
    display: flex;
    justify-content: space-between;
  }
  em {
    font-style: normal;
    color: var(--text);
  }
  input[type="checkbox"] {
    align-self: flex-start;
    width: 28px;
    height: 28px;
  }
</style>
