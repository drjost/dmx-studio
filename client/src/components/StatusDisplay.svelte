<script lang="ts">
  // The Status display (FR-913): tempo and beat, bar, scene, running effects
  // with their groups, speed master and grand master. On a phone the tempo
  // and beat stand in the top bar and only the rest is here (FR-914).
  import type { State } from "../protocol/State";
  import { statusView } from "../lib/displays";
  import { refreshMs, tempoOf } from "../lib/session";

  let { show, phone = false }: { show: State; phone?: boolean } = $props();

  // @req NFR-051
  const reduced =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;

  let now = $state(Date.now());
  $effect(() => {
    const every = refreshMs(tempoOf(show), reduced);
    const id = setInterval(() => (now = Date.now()), every === "frame" ? 40 : every);
    return () => clearInterval(id);
  });

  const view = $derived(statusView(show, now));
</script>

<!-- @req FR-913, FR-914 -->
<div class="status">
  {#if !phone}
    <div class="tempo">
      <span class="bpm mono">{view.bpm}</span>
      <span class="unit">BPM<br />bar {view.bar}</span>
      <span class="beats" role="img" aria-label={`Beat ${view.beat} of ${view.beats}`}>
        {#each { length: view.beats }, i (i)}
          <span class={["mark", { lit: view.beat === i + 1, first: i === 0 }]}></span>
        {/each}
      </span>
    </div>
  {/if}
  <dl>
    <dt>Scene</dt>
    <dd>{view.scene}</dd>
    {#if !phone}
      <dt>Speed</dt>
      <dd>Speed {view.speed}%</dd>
      <dt>Masters</dt>
      <dd>Grand master {view.grandMaster}%</dd>
    {/if}
  </dl>
  <span class="cap">Running effects</span>
  <ul>
    {#each view.effects as e (e.name)}
      <li><span class="dot" aria-hidden="true"></span><b>{e.name}</b> <span>{e.group}</span></li>
    {:else}
      <li class="none">None</li>
    {/each}
  </ul>
</div>

<style>
  .status {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 13px;
  }
  .tempo {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .bpm {
    font-size: 30px;
    font-weight: 700;
  }
  .unit {
    color: var(--muted);
    font-size: 11px;
    line-height: 1.3;
  }
  .beats {
    display: flex;
    gap: 5px;
    margin-left: auto;
  }
  .mark {
    width: 14px;
    height: 14px;
    border-radius: 7px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
  }
  .mark.lit {
    background: var(--accent);
  }
  .mark.lit.first {
    background: var(--warn);
  }
  dl {
    display: grid;
    grid-template-columns: 70px 1fr;
    gap: 4px 8px;
    margin: 0;
  }
  dt,
  .cap {
    color: var(--muted);
    font-size: 12px;
  }
  dd {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  li span {
    color: var(--muted);
  }
  li .dot {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--ok);
  }
  .none {
    color: var(--muted);
  }
</style>
