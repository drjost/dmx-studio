<script lang="ts">
  // The property panel of one fixture, opened from its block in the Channels
  // view (prototype board Channels): type, address, a link to the patch in
  // Setup, intensity, colour and position set by hand, "Release this
  // fixture" and "Locate" (US-150). Beside the workspace from 1280 px, else
  // a drawer or a sheet (FR-502).
  import { fullOnDouble } from "./lib/doubletap";
  import Panel from "./screens/Panel.svelte";
  import "./screens/board.css";
  import type { Attribute } from "./protocol/Attribute";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { attributeMax, levelDmx, releaseFixtureMessages } from "./lib/channelsview";
  import { SWATCHES, addressRange } from "./lib/channelsboard";
  import { propertyMessage } from "./lib/mixing";
  import { locateMessage } from "./lib/phonesetup";
  import { hasAttribute } from "./lib/fixtureattributes";
  import { levelOf } from "./lib/show";
  import { createHold } from "./lib/hold.svelte";

  let {
    show,
    id,
    mode,
    send,
    onsetup,
    onclose,
  }: {
    show: State;
    id: number;
    mode: "sheet" | "drawer" | "side";
    send: (message: ClientMessage) => void;
    onsetup: () => void;
    onclose: () => void;
  } = $props();

  const fixture = $derived(show.fixtures.find((f) => f.id === id));
  // @req FR-1607
  const has = (a: Attribute) => fixture !== undefined && hasAttribute(fixture, a);
  const handSet = $derived(releaseFixtureMessages(show, id).length > 0);
  // @req FR-1506
  const hold = createHold();
  const shown = (attribute: Attribute) =>
    hold.show(`${id}/${attribute}`, levelOf(show, [id], attribute));
  const intensity = $derived(Math.round(shown("Intensity")));
  const pan = $derived(shown("Pan"));
  const tilt = $derived(shown("Tilt"));

  // @req FR-349, FR-535
  function set(attribute: Attribute, level: number) {
    hold.move(`${id}/${attribute}`, level, () => levelOf(show, [id], attribute));
    send(propertyMessage([id], attribute, level));
  }

  // @req FR-349
  function swatch(rgb: [number, number, number]) {
    set("Red", (rgb[0] / 255) * 100);
    set("Green", (rgb[1] / 255) * 100);
    set("Blue", (rgb[2] / 255) * 100);
  }

  let dragging = false;
  // @req FR-349
  function aim(event: PointerEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const x = Math.min(Math.max((event.clientX - box.left) / box.width, 0), 1);
    const y = Math.min(Math.max((event.clientY - box.top) / box.height, 0), 1);
    set("Pan", x * 100);
    set("Tilt", (1 - y) * 100);
  }
  function down(event: PointerEvent) {
    dragging = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    aim(event);
  }
  function move(event: PointerEvent) {
    if (dragging) aim(event);
  }
  function key(event: KeyboardEvent) {
    const step = event.shiftKey ? 10 : 1;
    const by: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, step],
      ArrowDown: [0, -step],
    };
    const d = by[event.key];
    if (!d) return;
    event.preventDefault();
    set("Pan", Math.min(100, Math.max(0, pan + d[0])));
    set("Tilt", Math.min(100, Math.max(0, tilt + d[1])));
  }
</script>

<!-- @req FR-1560 -->
{#snippet reading(attribute: Attribute, name: string)}
  {#if fixture}
    {const max = $derived(attributeMax(show, fixture, attribute))}
    <span class="reading">
      {name} <span class="mono amber">{Math.round(shown(attribute))}%</span>
      {#if max}<small class="mono">{levelDmx(shown(attribute), max)}</small>{/if}
    </span>
  {/if}
{/snippet}

{#snippet content()}
  {#if fixture}
    <div class="grid">
      <div class="kv">
        <span class="k">Type</span><span class="v">
          {fixture.type_name} · {fixture.channels.length} ch
        </span>
      </div>
      <div class="kv">
        <span class="k">Address</span>
        <span class="v mono">
          {addressRange(
            fixture.universe,
            fixture.address,
            fixture.address + fixture.channels.length - 1,
          )}
        </span>
      </div>
    </div>
    <p class="patch">
      <button type="button" class="link" onclick={onsetup}>Change patch in Setup</button>
    </p>
    <div class="quick">
      <span class="k">Quick attributes</span>
      {#if has("Intensity")}
        <label class="field">
          {@render reading("Intensity", "Intensity")}
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={intensity}
            {@attach fullOnDouble()}
            oninput={(e) => set("Intensity", Number((e.target as HTMLInputElement).value))}
          />
        </label>
      {/if}
      {#if has("Red") && has("Green") && has("Blue")}
        <div class="field">
          <span>Colour</span>
          <div class="readings">
            {@render reading("Red", "R")}
            {@render reading("Green", "G")}
            {@render reading("Blue", "B")}
          </div>
          <div class="swatches">
            {#each SWATCHES as s (s.name)}
              <button
                type="button"
                aria-label={s.name}
                title={s.name}
                style={`background: ${s.hex}`}
                onclick={() => swatch(s.rgb)}
              ></button>
            {/each}
          </div>
        </div>
      {/if}
      {#if has("Pan") && has("Tilt")}
        <div class="field">
          <span>Position</span>
          <div class="readings">
            {@render reading("Pan", "Pan")}
            {@render reading("Tilt", "Tilt")}
          </div>
          <div
            class="pad"
            role="slider"
            tabindex="0"
            aria-label="Position"
            aria-valuetext={`Pan ${Math.round(pan)}%, tilt ${Math.round(tilt)}%`}
            aria-valuenow={Math.round(pan)}
            onpointerdown={down}
            onpointermove={move}
            onpointerup={() => (dragging = false)}
            onkeydown={key}
          >
            <span class="vline"></span><span class="hline"></span>
            <span class="dot" style={`left: ${pan}%; top: ${100 - tilt}%`}></span>
          </div>
        </div>
      {/if}
    </div>
  {:else}
    <p class="empty">This fixture no longer exists.</p>
  {/if}
{/snippet}

{#snippet actions()}
  <!-- @req FR-342 -->
  <button
    type="button"
    class="bbtn rel"
    disabled={!handSet}
    onclick={() => {
      for (const m of releaseFixtureMessages(show, id)) send(m);
    }}
  >
    Release this fixture
  </button>
  <!-- @req FR-214 -->
  <button type="button" class="bbtn" onclick={() => send(locateMessage(id))}>Locate</button>
{/snippet}

{#if mode === "side"}
  <aside class="board-root props" aria-label="Properties">
    <div class="head">
      <div class="titles">
        <h2>Properties</h2>
        <span class="sub">{fixture?.name ?? ""}</span>
      </div>
      <button type="button" class="x" aria-label="Close properties" onclick={onclose}>×</button>
    </div>
    <div class="body">{@render content()}</div>
    <div class="foot">{@render actions()}</div>
  </aside>
{:else}
  <Panel title={fixture?.name ?? "Fixture"} {mode} {onclose}>
    <div class="board-root sheetbody">
      <div class="body">{@render content()}</div>
      <div class="foot">{@render actions()}</div>
    </div>
  </Panel>
{/if}

<style>
  .props {
    width: 340px;
    flex: none;
    border-left: 1px solid var(--b-line);
    background: var(--b-panel);
    flex-direction: column;
  }
  .sheetbody {
    flex-direction: column;
    background: transparent;
  }
  .head {
    padding: 14px 16px;
    border-bottom: 1px solid var(--b-line);
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }
  .titles h2 {
    font-size: 15px;
    font-weight: 600;
  }
  .sub {
    font-size: 12px;
    color: var(--b-muted);
  }
  .x {
    min-height: 0;
    width: 40px;
    height: 40px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--b-muted);
    font-size: 18px;
  }
  .body {
    flex: 1;
    overflow: auto;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .kv {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .k {
    font-size: 12px;
    color: var(--b-muted);
    font-weight: 600;
  }
  .v {
    font-size: 13px;
  }
  .patch {
    margin: 0;
  }
  .link {
    min-height: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--b-link);
    font-size: 13px;
    font-weight: 400;
    text-decoration: underline;
  }
  .quick {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 12px;
    border-top: 1px solid var(--b-line);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
  }
  .readings {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .reading {
    white-space: nowrap;
  }
  .reading small {
    color: var(--b-muted);
  }
  .amber {
    color: var(--b-amber);
  }
  .field input[type="range"] {
    accent-color: var(--b-amber);
    --fader-fill: var(--b-amber);
    height: 28px;
  }
  .swatches {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 6px;
  }
  .swatches button {
    min-height: 0;
    height: 40px;
    border-radius: 8px;
    border: 1px solid var(--b-line-2);
    padding: 0;
  }
  .pad {
    height: 150px;
    border-radius: 10px;
    border: 1px solid var(--b-line-2);
    background: var(--b-bg);
    position: relative;
    touch-action: none;
  }
  .vline {
    position: absolute;
    left: 50%;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--b-line);
  }
  .hline {
    position: absolute;
    top: 50%;
    left: 0;
    right: 0;
    height: 1px;
    background: var(--b-line);
  }
  .dot {
    position: absolute;
    width: 16px;
    height: 16px;
    margin: -8px 0 0 -8px;
    border-radius: 8px;
    background: var(--b-amber);
  }
  .foot {
    padding: 12px 16px;
    border-top: 1px solid var(--b-line);
    display: flex;
    gap: 8px;
  }
  .foot .bbtn {
    height: 44px;
    font-size: 14px;
  }
  .foot .rel {
    flex: 1;
  }
  .empty {
    color: var(--b-muted);
  }
</style>
