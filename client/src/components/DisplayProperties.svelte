<script lang="ts">
  // The properties of a display (FR-908): what it shows, which values, how
  // the tiles are laid out, and a preview with live values. No targets,
  // behaviour or MIDI link (FR-907).
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { Link } from "../protocol/Link";
  import type { MeterSource } from "../protocol/MeterSource";
  import type { State } from "../protocol/State";
  import { displayOf, meterBars, type Settings } from "../lib/displays";
  import DisplayControl from "./DisplayControl.svelte";
  import TargetPicker from "./TargetPicker.svelte";

  let {
    control,
    show,
    send,
    onset,
  }: {
    control: Control;
    show: State;
    send: (message: ClientMessage) => void;
    onset: (change: Partial<Settings>) => void;
  } = $props();

  const settings = $derived(displayOf(control));
  const tiles = $derived(control.kind === "FixtureColours" || control.kind === "FixturePlan");
  const names = $derived(meterBars(show, control, []));
  let picking = $state(false);

  const asLink = (m: MeterSource): Link[] =>
    m.type === "Output" ? [] : [m as Extract<MeterSource, Link>];

  function picked(links: Link[]) {
    const channels = links.flatMap((l): MeterSource[] =>
      l.type === "Channel" || l.type === "GroupChannel" ? [l] : [],
    );
    onset({ meters: [...channels, ...settings.meters.filter((m) => m.type === "Output")] });
    picking = false;
  }

  /** The outputs of the effect instances that publish a lane. */
  const outputs = $derived(
    (show.effects?.instances ?? []).flatMap((i) =>
      (show.effects?.definitions?.find((d) => d.name === i.definition)?.outputs ?? [])
        .filter((o) => o.lane !== null)
        .map((o) => ({ instance: i.name, output: o.name })),
    ),
  );
  function addOutput(at: string) {
    const output = outputs[Number(at)];
    if (output) onset({ meters: [...settings.meters, { type: "Output", ...output }] });
  }
</script>

<!-- @req FR-908 -->
{#if tiles}
  <label class="field">
    Group
    <select
      value={settings.group ?? ""}
      onchange={(e) => onset({ group: (e.target as HTMLSelectElement).value || null })}
    >
      <option value="">choose…</option>
      {#each show.groups as g (g.name)}
        <option value={g.name}>{g.name} ({g.fixtures.length})</option>
      {/each}
    </select>
  </label>
{:else if control.kind === "LevelMeter"}
  <div class="field">
    <span>Channels</span>
    {#each names as bar, i (bar.key)}
      <span class="row">
        <span>{bar.name}</span>
        <button
          type="button"
          class="plain x"
          aria-label={`Remove ${bar.name}`}
          onclick={() => onset({ meters: settings.meters.filter((_, at) => at !== i) })}
        >
          ×
        </button>
      </span>
    {/each}
    <button type="button" class="dashed" onclick={() => (picking = true)}>
      Choose channels and group channels…
    </button>
    {#if outputs.length > 0}
      <select
        aria-label="Add an effect output"
        value=""
        onchange={(e) => {
          addOutput((e.target as HTMLSelectElement).value);
          (e.target as HTMLSelectElement).value = "";
        }}
      >
        <option value="">+ Effect output…</option>
        {#each outputs as o, i (i)}
          <option value={String(i)}>{o.instance} · {o.output}</option>
        {/each}
      </select>
    {/if}
  </div>
{:else}
  <span class="field">Tempo and beat, current scene, running effects and the speed master.</span>
{/if}

{#if tiles}
  <div class="field">
    <span>Layout</span>
    <div class="segment" role="group" aria-label="Layout">
      {#each ["Row", "Grid"] as const as l (l)}
        <button
          type="button"
          class={{ on: settings.layout === l }}
          aria-pressed={settings.layout === l}
          onclick={() => onset({ layout: l })}
        >
          {l}
        </button>
      {/each}
    </div>
  </div>
{/if}

{#if control.kind !== "Status"}
  <div class="field">
    <span>Value shown</span>
    <div class="segment" role="group" aria-label="Value shown">
      {#each [["Output", "Output"], ["BeforeMasters", "Before masters"]] as const as [v, text] (v)}
        <button
          type="button"
          class={{ on: settings.shown === v }}
          aria-pressed={settings.shown === v}
          onclick={() => onset({ shown: v })}
        >
          {text}
        </button>
      {/each}
    </div>
  </div>
{/if}

{#if tiles}
  {#each [["intensity_bar", "Show intensity bar under each tile"], ["tap_values", "Press a tile to show values and source"], ["names", "Show fixture names"]] as const as [key, text] (key)}
    <label class="check">
      <input
        type="checkbox"
        checked={settings[key]}
        onchange={(e) => onset({ [key]: (e.target as HTMLInputElement).checked })}
      />
      {text}
    </label>
  {/each}
{/if}

<div class="field">
  <span>Preview</span>
  <div class="preview" inert>
    <DisplayControl {control} {show} {send} />
  </div>
</div>

{#if picking}
  <TargetPicker
    {show}
    chosen={settings.meters.flatMap(asLink)}
    title="What the meter shows"
    onapply={picked}
    onclose={() => (picking = false)}
  />
{/if}

<style>
  .segment {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .segment button {
    min-height: 44px;
    padding: 0;
    color: var(--muted);
    border-color: var(--line-strong);
  }
  .segment button.on {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--text);
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .preview {
    height: 180px;
  }
  /* The panel is narrow: a long name wraps instead of being cut off (FR-908). */
  /* @req FR-908, FR-909 */
  .preview :global(.name) {
    white-space: normal;
    overflow-wrap: anywhere;
    text-align: center;
  }
</style>
