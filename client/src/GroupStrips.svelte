<script lang="ts">
  // The group strips of the Channels view: one fader per group channel with
  // its value or "not set" and how many fixtures it passes it to (US-148).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import { groupChannelText, type Strip } from "./lib/channelsview";
  import { groupChannelFaderMessage } from "./lib/mixing";
  import { createHold } from "./lib/hold.svelte";

  let { strips, send }: { strips: Strip[]; send: (message: ClientMessage) => void } = $props();

  // @req FR-1506
  const hold = createHold();
  const levelOfChannel = (group: string, channel: string) =>
    strips.find((s) => s.group === group)?.channels.find((c) => c.name === channel)?.level ?? 0;

  function move(group: string, channel: string, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    hold.move(`${group}/${channel}`, level, () => levelOfChannel(group, channel));
    send(groupChannelFaderMessage(group, channel, level));
  }
</script>

<!-- @req FR-345 -->
<div class="strips">
  {#each strips as strip (strip.group)}
    <div class="strip" role="group" aria-label={`Group ${strip.group}`}>
      <div class="band">{strip.group}</div>
      {#if strip.channels.length === 0}
        <p class="hint">No group channels.</p>
      {/if}
      <div class="faders">
        {#each strip.channels as c (c.name)}
          <div class={["fader", { hand: c.level !== null }]}>
            <!-- @req FR-714 -->
            <span class="name">{c.label ?? c.name}</span>
            <input
              class="fader-vertical"
              type="range"
              min="0"
              max="100"
              step="1"
              aria-label={`${strip.group} › ${c.label ?? c.name}`}
              value={hold.show(`${strip.group}/${c.name}`, c.level ?? 0)}
              oninput={(e) => move(strip.group, c.name, e)}
            />
            <output>{groupChannelText(c.level)}</output>
            <span class="meta">→ {c.passes}</span>
            {#if c.level !== null}
              <!-- @req FR-1593, NFR-043 -->
              <button
                type="button"
                class="release"
                aria-label={`Release ${strip.group} › ${c.label ?? c.name}`}
                onclick={() => send(groupChannelFaderMessage(strip.group, c.name, null))}
              >
                By hand ×
              </button>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  .strips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--pad);
    margin-bottom: var(--pad);
  }
  .strip {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 0 0 var(--gap);
  }
  .band {
    padding: 4px 8px;
    border-bottom: 3px solid var(--accent);
    font-weight: 600;
  }
  .faders {
    display: flex;
    gap: 2px;
    padding: var(--gap) var(--gap) 0;
  }
  .fader {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 4.5rem;
    font-size: var(--fs-label);
  }
  .fader input {
    writing-mode: vertical-lr;
    direction: rtl;
    height: 120px;
    width: var(--touch);
  }
  .fader.hand output {
    color: var(--accent);
  }
  .name {
    font-weight: 600;
  }
  .meta {
    color: var(--muted);
  }
  .release {
    min-height: var(--control-h);
    padding: 0 4px;
    font-size: var(--fs-label);
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
