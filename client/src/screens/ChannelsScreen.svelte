<script lang="ts">
  // Channels: select fixtures and set them by hand, and every channel of a
  // universe as a fader (ADR-0063). The channel faders of UI concept 2
  // replace this screen's content in a later step.
  import ChannelView from "../ChannelView.svelte";
  import GroupMixer from "../GroupMixer.svelte";
  import { propertyMessage } from "../lib/mixing";
  import type { Attribute } from "../protocol/Attribute";
  import { attributesOf, levelOf, toggle } from "../lib/show";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const attributes = $derived(attributesOf(ctx.show, ctx.selection));

  function set(attribute: Attribute, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    // @req FR-535
    ctx.send(propertyMessage(ctx.selection, attribute, level));
  }
</script>

<section>
  <h2>Select fixtures</h2>
  {#if ctx.show.fixtures.length === 0}
    <p class="empty">No fixtures yet. Add them under Setup.</p>
  {:else}
    <ul class="list fixtures">
      {#each ctx.show.fixtures as f (f.id)}
        <li class={{ selected: ctx.selection.includes(f.id) }}>
          <label>
            <input
              type="checkbox"
              checked={ctx.selection.includes(f.id)}
              onchange={() => ctx.select(toggle(ctx.selection, f.id))}
            />
            <span class="grow">{f.name}</span>
            <span class="meta">{f.type_name} · U{f.universe}.{f.address}</span>
          </label>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if attributes.length > 0}
  <section>
    <div class="heading">
      <h2>Selected fixtures</h2>
      <!-- @req FR-214 -->
      <button type="button" onclick={() => ctx.send({ type: "Locate", fixtures: ctx.selection })}>
        Locate
      </button>
      <!-- @req FR-339, FR-535 -->
      {#if (ctx.show.by_hand ?? []).some((h) => ctx.selection.includes(h.fixture))}
        <button
          type="button"
          title="Release the values set by hand on the selected fixtures"
          onclick={() => ctx.send({ type: "ReleaseByHand", fixtures: ctx.selection })}
        >
          Release by hand
        </button>
      {/if}
    </div>
    <div class="list">
      {#each attributes as attribute (attribute)}
        <label class="fader">
          <span>{attribute}</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={levelOf(ctx.show, ctx.selection, attribute)}
            oninput={(e) => set(attribute, e)}
          />
          <output>{Math.round(levelOf(ctx.show, ctx.selection, attribute))} %</output>
        </label>
      {/each}
    </div>
  </section>
{/if}

<!-- @req FR-350, FR-537, FR-541 -->
<GroupMixer show={ctx.show} send={ctx.send} />

<ChannelView show={ctx.show} send={ctx.send} />

<style>
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .heading h2 {
    margin: 0;
  }
  .fixtures label {
    flex: 1;
    min-width: 0;
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
    cursor: pointer;
  }
  .fixtures li.selected {
    background: var(--accent-bg);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .fader {
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
    padding: 0 10px;
    border-top: 1px solid var(--line);
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
  }
  .fader:first-child {
    border-top: 0;
  }
  .fader span {
    width: 5.5rem;
  }
  .fader input {
    flex: 1;
  }
  .fader output {
    width: 3rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
</style>
