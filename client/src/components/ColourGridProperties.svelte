<script lang="ts">
  // The colours and the intensity setting of a Colour grid in the properties
  // of edit mode (FR-1165, FR-1166).
  import type { Control } from "../protocol/Control";
  import {
    addGridColour,
    GRID_CHANNELS,
    gridColours,
    moveGridColour,
    removeGridColour,
    renameGridColour,
    screenColour,
    setGridIntensity,
    setGridValue,
  } from "../lib/colourgrid";

  let { control, onchange }: { control: Control; onchange: (next: Control) => void } = $props();

  const colours = $derived(gridColours(control));
  const value = (e: Event) => (e.target as HTMLInputElement).value;
</script>

<div class="field">
  <span>Colours · values 0 to 255</span>
  {#each colours as c, i (c.name)}
    <div class="colour" role="group" aria-label={c.name}>
      <div class="head">
        <span class="mark" style:background={screenColour(c)}></span>
        <input
          type="text"
          value={c.name}
          aria-label={`Name of ${c.name}`}
          onchange={(e) => onchange(renameGridColour(control, c.name, value(e)))}
        />
        <button
          type="button"
          class="plain"
          aria-label={`Move ${c.name} up`}
          disabled={i === 0}
          onclick={() => onchange(moveGridColour(control, c.name, -1))}
        >
          ↑
        </button>
        <button
          type="button"
          class="plain"
          aria-label={`Move ${c.name} down`}
          disabled={i === colours.length - 1}
          onclick={() => onchange(moveGridColour(control, c.name, 1))}
        >
          ↓
        </button>
        <button
          type="button"
          class="plain"
          aria-label={`Remove ${c.name}`}
          onclick={() => onchange(removeGridColour(control, c.name))}
        >
          ×
        </button>
      </div>
      <div class="values">
        {#each GRID_CHANNELS as [attribute, key] (attribute)}
          <label>
            {attribute === "UV" ? "UV" : attribute[0]}
            <input
              type="number"
              class="mono"
              min="0"
              max="255"
              value={c[key]}
              aria-label={`${attribute} of ${c.name}`}
              onchange={(e) => onchange(setGridValue(control, c.name, key, Number(value(e))))}
            />
          </label>
        {/each}
      </div>
    </div>
  {/each}
  <button type="button" class="dashed" onclick={() => onchange(addGridColour(control))}>
    Add colour
  </button>
  <label class="check">
    <input
      type="checkbox"
      checked={control.grid_intensity !== undefined}
      onchange={(e) =>
        onchange(
          setGridIntensity(control, (e.target as HTMLInputElement).checked ? 100 : undefined),
        )}
    />
    Also set intensity to
    <input
      type="number"
      class="mono percent"
      min="0"
      max="100"
      step="5"
      value={control.grid_intensity ?? 100}
      disabled={control.grid_intensity === undefined}
      aria-label="Intensity in percent"
      onchange={(e) => onchange(setGridIntensity(control, Number(value(e))))}
    />
    %
  </label>
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .colour {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px;
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .head,
  .check {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .head input {
    flex: 1;
    min-width: 0;
  }
  .mark {
    width: 20px;
    height: 20px;
    flex: none;
    border-radius: 4px;
    border: 1px solid var(--line-strong);
  }
  .values {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
  }
  .values label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-label);
  }
  .values input {
    width: 100%;
    min-width: 0;
  }
  .percent {
    width: 4.5rem;
  }
</style>
