<script lang="ts">
  // Colour palettes: named colours applied to the selection or a group (US-026).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { paletteButtons, rgbOf } from "./lib/palettes";

  let {
    show,
    selection,
    send,
  }: { show: State; selection: number[]; send: (message: ClientMessage) => void } = $props();

  let name = $state("");
  let colourName = $state("");
  let colour = $state("#ffffff");
  // Where a touched colour goes: "" for the selection, else a group name.
  let target = $state("");

  // @req FR-057
  function save(event: SubmitEvent) {
    event.preventDefault();
    const colours = colourName.trim() === "" ? [] : [{ name: colourName, colour: rgbOf(colour) }];
    send({ type: "SavePalette", name, colours });
    name = "";
    colourName = "";
  }

  // @req FR-058, FR-059
  function apply(palette: string, colour: string) {
    if (target !== "") {
      send({ type: "ApplyPaletteColourToGroup", group: target, palette, colour });
    } else if (selection.length > 0) {
      send({ type: "ApplyPaletteColour", fixtures: selection, palette, colour });
    }
  }

  // @req FR-063
  function renamePalette(from: string) {
    const to = prompt(`New name for the palette "${from}"`, from);
    if (to !== null && to.trim() !== from) send({ type: "RenamePalette", from, to });
  }

  // @req FR-063
  function addColour(palette: string) {
    const name = prompt(`Name of the new colour in "${palette}"`);
    if (name !== null && name.trim() !== "") {
      send({ type: "AddPaletteColour", palette, colour: { name, colour: rgbOf("#ffffff") } });
    }
  }

  // @req FR-063
  function renameColour(palette: string, from: string) {
    const to = prompt(`New name for the colour "${from}"`, from);
    if (to !== null && to.trim() !== from) send({ type: "RenamePaletteColour", palette, from, to });
  }
</script>

<section>
  <h2>Palettes</h2>
  <form onsubmit={save}>
    <label class="wide">Name <input bind:value={name} placeholder="palette name" /></label>
    <label class="wide">
      First colour <input bind:value={colourName} placeholder="colour name" />
    </label>
    <input type="color" bind:value={colour} aria-label="Value of the first colour" />
    <button type="submit">Save palette</button>
  </form>
  {#if show.palettes.length === 0}
    <p class="empty">No palettes yet. Save named colours as a palette.</p>
  {:else}
    <div class="toolbar">
      <label>
        Apply to
        <select bind:value={target}>
          <option value="">the selection</option>
          {#each show.groups as g (g.name)}
            <option value={g.name}>group {g.name}</option>
          {/each}
        </select>
      </label>
    </div>
    <ul class="list palettes">
      {#each show.palettes as palette (palette.name)}
        <li class="palette">
          <div class="heading">
            <strong class="grow">{palette.name}</strong>
            <button onclick={() => addColour(palette.name)}>Add colour</button>
            <button onclick={() => renamePalette(palette.name)}>Rename</button>
          </div>
          <ul class="colours">
            {#each paletteButtons(palette) as c, i (c.name)}
              <li>
                <button
                  class="swatch"
                  style:--swatch={c.css}
                  disabled={target === "" && selection.length === 0}
                  onclick={() => apply(palette.name, c.name)}
                >
                  <span class="chip" aria-hidden="true"></span>{c.name}
                </button>
                <input
                  type="color"
                  value={c.css}
                  aria-label={`Value of ${c.name}`}
                  onchange={(e) =>
                    send({
                      type: "SetPaletteColour",
                      palette: palette.name,
                      colour: c.name,
                      value: rgbOf((e.target as HTMLInputElement).value),
                    })}
                />
                <button
                  aria-label={`Move ${c.name} forward`}
                  disabled={i === 0}
                  onclick={() =>
                    send({
                      type: "MovePaletteColour",
                      palette: palette.name,
                      colour: c.name,
                      index: i - 1,
                    })}
                >
                  ↑
                </button>
                <button onclick={() => renameColour(palette.name, c.name)}>Rename</button>
                <button
                  class="danger"
                  onclick={() =>
                    send({ type: "RemovePaletteColour", palette: palette.name, colour: c.name })}
                >
                  Remove
                </button>
              </li>
            {/each}
          </ul>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  form {
    margin-bottom: var(--gap);
  }
  .wide {
    flex: 1 1 9rem;
  }
  .palette {
    flex-direction: column;
    align-items: stretch;
  }
  .heading {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  .colours {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .colours li {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  .swatch {
    flex: 1;
    min-width: 0;
    justify-content: flex-start;
    gap: var(--gap);
  }
  .chip {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
    background: var(--swatch);
    flex: none;
  }
  .palettes button:not(.swatch) {
    min-height: 24px;
    padding: 0 8px;
    font-size: var(--fs-small);
  }
  input[type="color"] {
    width: var(--control-h);
    height: var(--control-h);
    padding: 0;
    border: 1px solid var(--line);
    background: transparent;
  }
</style>
