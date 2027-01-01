<script lang="ts">
  // @req FR-1629: describe and add steps beside the definition.
  import { STEPS } from "../lib/effects";
  import type { StepKind } from "../protocol/StepKind";

  let { add, full }: { add: (kind: StepKind) => void; full: boolean } = $props();
  const kinds = Object.keys(STEPS) as StepKind[];
  const groups = [
    { name: "Make", colour: "var(--ok)", hint: "adds a lane" },
    { name: "Change", colour: "var(--accent-text)", hint: "works on a lane" },
    { name: "Distribute", colour: "var(--lane-number)", hint: "per fixture" },
    { name: "Time", colour: "var(--lane-time)", hint: "over time" },
    { name: "Script", colour: "var(--lane-script)", hint: "when no step fits" },
  ] as const;
  const recipes = [
    ["Colour chase", "Clock → Spread → Colour list"],
    ["Rainbow", "Clock → Spread → Hue"],
    ["Circle or ballyhoo", "Clock → Spread → Shape"],
    ["Dimmer chase", "Clock → Spread → Wave → Range"],
    ["Odd/even flip", "Clock → Wave (square) → Pattern → Math (multiply)"],
    ["Flicker", "Random → Smooth → Range"],
    ["Hit on a button", "Envelope (Trigger ← button) → Range"],
  ];
  const signs = [
    ["Signs", "+ − * / % ^ ( )"],
    ["Compare", "< > <= >= == != give 1 or 0"],
    ["Choose", "if(condition, a, b): a when the condition is not 0"],
    ["Functions", "sin cos abs min max floor sqrt pow clamp noise"],
    ["Variables", "t beat i n value, plus every lane at this step by name"],
    ["Constant", "pi"],
    ["Result", "0–1 is mapped onto a DMX lane's range; a Number lane takes it as it is."],
    ["Limits", "256 characters per formula, no loops, no memory between frames."],
  ];
  let search = $state("");
  let folded: Record<string, boolean> = $state({});
  let selected: StepKind | undefined = $state();
  const searching = $derived(search.trim() !== "");
  const matches = (kind: StepKind) =>
    STEPS[kind].title.toLowerCase().includes(search.trim().toLowerCase());
</script>

<nav class="step-library" aria-label="Step library">
  <label class="search">
    Search steps<input aria-label="Search steps" type="search" bind:value={search} />
  </label>
  <p class="hint">A setting marked ← can also come from a lane.</p>
  {#if full}<p class="limit">This effect has its 16 steps; remove one to add another.</p>{/if}
  {#each groups as { name: group, colour, hint } (group)}
    {const found = $derived(kinds.filter((kind) => STEPS[kind].group === group && matches(kind)))}
    {const open = $derived(searching ? found.length > 0 : !folded[group])}
    <section>
      <button
        type="button"
        class="branch"
        aria-label={`${open ? "Fold" : "Unfold"} ${group}`}
        aria-expanded={open}
        onclick={() => (folded[group] = !folded[group])}
      >
        {open ? "▾" : "▸"}
        <span class="key" style:background={colour}></span>
        {group} <span class="group-hint">{hint}</span>
      </button>
      {#if open}
        {#each found as kind (kind)}
          <div class="entry">
            <div class="row">
              <button
                type="button"
                class="pick"
                aria-expanded={selected === kind}
                onclick={() => (selected = selected === kind ? undefined : kind)}
              >
                {STEPS[kind].title}
              </button>
              <button
                type="button"
                class="add"
                aria-label={`Add ${STEPS[kind].title}`}
                disabled={full}
                onclick={() => add(kind)}
              >
                +
              </button>
            </div>
            {#if selected === kind}
              <div class="detail">
                {#if kind === "Script"}
                  <p>One formula per lane. Reads lanes by name.</p>
                  <p class="mono formula">0.5 + size * 0.25 * cos(phase * 2 * pi)</p>
                  <p>one formula per lane</p>
                  <h3>The language</h3>
                  <dl>
                    {#each signs as [term, description] (term)}<dt>{term}</dt>
                      <dd>{description}</dd>{/each}
                  </dl>
                {:else}
                  <p>{STEPS[kind].what}</p>
                  {#if STEPS[kind].settings.length}
                    <div class="settings">
                      {#each STEPS[kind].settings as setting (setting.name)}<span>
                          {setting.label} <span class="lane">←</span>
                        </span>{/each}
                    </div>
                  {/if}
                  <p class="writes">{STEPS[kind].result}</p>
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      {/if}
    </section>
  {/each}
  {#if !kinds.some(matches)}<p class="hint">No step</p>{/if}
  <section>
    <button
      type="button"
      class="branch"
      aria-label={`${folded.recipes ? "Unfold" : "Fold"} Building a basic effect`}
      aria-expanded={!folded.recipes}
      onclick={() => (folded.recipes = !folded.recipes)}
    >
      {folded.recipes ? "▸" : "▾"} Building a basic effect
    </button>
    {#if !folded.recipes}<div class="recipes">
        {#each recipes as [name, chain] (name)}<p><strong>{name}</strong> {chain}</p>{/each}
      </div>{/if}
  </section>
</nav>

<style>
  .step-library {
    flex: 0 0 260px;
    box-sizing: border-box;
    overflow: auto;
    padding: 12px 10px 24px;
    border-left: 1px solid var(--line);
    background: var(--surface);
  }
  /* The drawer brings its own edge and padding. */
  :global(.sheet) .step-library {
    border: 0;
    padding: 0;
  }
  .key {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .group-hint {
    font-size: 12px;
    font-weight: 400;
    color: var(--muted);
  }
  .search {
    display: grid;
    gap: 5px;
    font-size: 12px;
    color: var(--muted);
  }
  input {
    box-sizing: border-box;
    width: 100%;
    min-height: 36px;
  }
  .hint,
  .limit {
    font-size: 12px;
    line-height: 1.4;
    color: var(--muted);
  }
  .limit {
    color: var(--warn);
  }
  section {
    border-top: 1px solid var(--line);
  }
  button {
    color: var(--text);
    cursor: pointer;
  }
  .branch {
    display: block;
    width: 100%;
    min-height: 38px;
    border: 0;
    background: transparent;
    text-align: left;
    font-weight: 700;
  }
  .row {
    display: flex;
    align-items: stretch;
    gap: 4px;
  }
  .pick {
    flex: 1;
    justify-content: flex-start;
    min-width: 0;
    min-height: 36px;
    padding: 4px 8px;
    border: 0;
    background: transparent;
    text-align: left;
  }
  .pick[aria-expanded="true"] {
    background: var(--surface-2);
  }
  .add {
    flex: 0 0 36px;
    min-height: 36px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--surface-2);
  }
  .add:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .detail {
    padding: 4px 8px 10px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--muted);
  }
  .detail p {
    margin: 4px 0 8px;
  }
  .settings {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .settings > span {
    padding: 2px 5px;
    border: 1px solid var(--line-strong);
    border-radius: 4px;
  }
  .lane {
    color: var(--accent-text);
  }
  .writes {
    color: var(--ok);
  }
  .formula {
    padding: 6px;
    background: var(--bg);
    overflow-wrap: anywhere;
  }
  h3 {
    font-size: 12px;
    color: var(--text);
  }
  dl {
    display: grid;
    grid-template-columns: 68px minmax(0, 1fr);
    gap: 5px;
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .recipes {
    padding: 0 8px;
    font-size: 12px;
    line-height: 1.4;
  }
  @media (pointer: coarse) {
    input,
    .branch,
    .pick,
    .add {
      min-height: 44px;
    }
    .add {
      flex-basis: 44px;
    }
  }
</style>
