<script lang="ts">
  // The step library (Library.dc.html): the steps in their groups with what
  // they do and what they write, the Script step, the formula language and
  // recipes for basic effects.
  import Dialog from "./Dialog.svelte";
  import { LATER_STEPS, STEPS } from "../lib/effects";
  import type { StepKind } from "../protocol/StepKind";

  let { add, full, close }: { add: (kind: StepKind) => void; full: boolean; close: () => void } =
    $props();

  const kinds = Object.keys(STEPS) as StepKind[];
  const groups = [
    { name: "Make", colour: "#3fcf8e", hint: "adds a lane" },
    { name: "Change", colour: "#8ab8ff", hint: "works on a lane" },
  ] as const;
  const later = [
    { name: "Distribute", colour: "#c792ea", hint: "per fixture" },
    { name: "Time", colour: "#5fd4c4", hint: "over time" },
  ] as const;
  const recipes = [
    ["Colour fade", "Clock → Colour list"],
    ["Rainbow", "Clock → Hue"],
    ["Circle or ballyhoo", "Clock → Shape"],
    ["Dimmer pulse", "Clock → Wave → Range"],
    ["Flicker", "Random → Smooth → Range"],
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
</script>

<Dialog title="Step library" width={1320} {close}>
  <p class="intro">
    A setting marked <span class="from">←</span> can also come from a lane.
    {full ? "This effect has its 16 steps; remove one to add another." : "Choose a step to add it."}
  </p>
  <div class="columns">
    {#each groups as group (group.name)}
      <div class="column">
        <div class="group">
          <span class="key" style:background={group.colour}></span><b>{group.name}</b>
          <span>{group.hint}</span>
        </div>
        {#each kinds.filter((k) => STEPS[k].group === group.name) as kind (kind)}
          <button
            type="button"
            class="cd"
            style:border-left-color={group.colour}
            disabled={full}
            onclick={() => add(kind)}
          >
            <b>{STEPS[kind].title}</b>
            <span class="what">{STEPS[kind].what}</span>
            <span class="set">
              {#each STEPS[kind].settings as s (s.name)}
                <span class="st">{s.label}<span class="from">←</span></span>
              {/each}
            </span>
            <span class="writes">{STEPS[kind].result}</span>
          </button>
        {/each}
      </div>
    {/each}
    <div class="column">
      {#each later as group (group.name)}
        <div class="group">
          <span class="key" style:background={group.colour}></span><b>{group.name}</b>
          <span>{group.hint}</span>
        </div>
        {#each LATER_STEPS.filter((s) => s.group === group.name) as s (s.title)}
          <div class="cd later" style:border-left-color={group.colour}>
            <span class="head"><b class="fx-grow">{s.title}</b><em>not yet</em></span>
            <span class="what">{s.what}</span>
          </div>
        {/each}
      {/each}
    </div>
    <div class="column">
      <div class="group">
        <span class="key" style:background="#f5a524"></span><b>Script</b>
        <span>when no step fits</span>
      </div>
      <button type="button" class="cd script" disabled={full} onclick={() => add("Script")}>
        <b>Script</b>
        <span class="what">One formula per lane. Reads lanes by name.</span>
        <span class="mono formula">0.5 + size * 0.25 * cos(phase * 2 * pi)</span>
        <span class="writes">one formula per lane</span>
      </button>
      <div class="cd">
        <b>The language</b>
        <dl>
          {#each signs as [term, text] (term)}
            <dt>{term}</dt>
            <dd>{text}</dd>
          {/each}
        </dl>
      </div>
      <div class="cd">
        <b>Building a basic effect</b>
        {#each recipes as [name, chain] (name)}
          <span class="what"><strong>{name}</strong> {chain}</span>
        {/each}
      </div>
    </div>
  </div>
</Dialog>

<style>
  .intro {
    margin: 0;
    color: var(--muted);
  }
  .from {
    margin-left: 3px;
    color: var(--accent-text);
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 16px;
    align-items: start;
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--faint);
  }
  .group b {
    color: var(--text);
    font-size: 13px;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .key {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .cd {
    box-sizing: border-box;
    height: auto;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    padding: 11px 13px;
    border: 1px solid var(--line);
    border-left: 3px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
    text-align: left;
    white-space: normal;
  }
  .cd.later {
    opacity: 0.55;
  }
  .cd.script {
    border-color: var(--warn);
  }
  .head {
    display: flex;
    gap: 8px;
  }
  em {
    font-size: 10px;
    font-style: normal;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .what {
    font-size: 12px;
    font-weight: 400;
    line-height: 1.45;
    color: var(--muted);
  }
  .what strong {
    color: var(--text);
  }
  .set {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .st {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 6px;
    border: 1px solid var(--line-strong);
    border-radius: 5px;
    background: var(--surface-2);
    color: var(--label);
    font-size: 11px;
    font-weight: 500;
  }
  .writes {
    font-size: 12px;
    font-weight: 500;
    color: var(--ok);
  }
  .formula {
    padding: 6px 8px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--bg);
    font-size: 12px;
  }
  dl {
    display: grid;
    grid-template-columns: 80px minmax(0, 1fr);
    gap: 6px;
    margin: 0;
    font-size: 12px;
    color: var(--label);
  }
  dt {
    color: var(--faint);
  }
  dd {
    margin: 0;
  }
</style>
