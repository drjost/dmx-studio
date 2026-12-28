<script lang="ts">
  // The Latch choice and the Press and Release lists of a button in its
  // properties: add, change, remove and drag actions (FR-1070, ADR-0125).
  import type { Action } from "../protocol/Action";
  import type { Control } from "../protocol/Control";
  import type { Layout } from "../protocol/Layout";
  import type { State } from "../protocol/State";
  import { actionLink, toActions } from "../lib/actions";
  import {
    ACTION_KINDS,
    addAction,
    changeAction,
    isSessionAction,
    moveAction,
    removeAction,
    setLatch,
    type Context,
    type Field,
    type Place,
    type Section,
  } from "../lib/buttonactions";
  import { isMissing } from "../lib/controls";
  import { targetColour } from "../lib/livecard";
  import { actionName, targetName } from "../lib/pages";

  let {
    control,
    layout,
    show,
    onchange,
  }: {
    control: Control;
    layout: Layout;
    show: State;
    /** The button with its lists as they are to be written. */
    onchange: (next: Control) => void;
  } = $props();

  const context: Context = $derived({ show, layout, control });
  const lists = $derived(toActions(control));
  const SECTIONS: { section: Section; name: string }[] = [
    { section: "press", name: "Press" },
    { section: "release", name: "Release" },
  ];
  // @req FR-1261
  const kinds = Object.entries(ACTION_KINDS).filter(([, k]) => !k.session);
  const groups = [...new Set(kinds.map(([, k]) => k.group))];

  // @req FR-1074
  function missing(action: Action): boolean {
    if (isMissing(action, show)) return true;
    if (action.type === "GoToPage") {
      return action.page !== undefined && !layout.pages.some((p) => p.name === action.page);
    }
    return action.type === "FlashFixture" && !show.fixtures.some((f) => f.id === action.fixture);
  }

  function add(section: Section, type: string) {
    const action = ACTION_KINDS[type as Action["type"]]?.make(context);
    if (action) onchange(addAction(control, section, action));
  }

  let dragged: Place | undefined;
  function start(event: DragEvent, place: Place) {
    dragged = place;
    event.dataTransfer?.setData("text/plain", `${place.section} ${String(place.index)}`);
  }
  function drop(event: DragEvent, to: Place) {
    event.preventDefault();
    event.stopPropagation();
    if (dragged) onchange(moveAction(control, dragged, to));
    dragged = undefined;
  }

  function set(section: Section, index: number, action: Action) {
    onchange(changeAction(control, section, index, action));
  }
  const value = (e: Event) => (e.target as HTMLInputElement | HTMLSelectElement).value;
  function numberOf(e: Event): number | undefined {
    const text = value(e).trim();
    return text === "" || !Number.isFinite(Number(text)) ? undefined : Number(text);
  }
  function toggled(ids: number[], id: number, on: boolean): number[] {
    return on ? [...ids, id] : ids.filter((i) => i !== id);
  }
  const choicesOf = (field: Field) => (field.input === "number" ? [] : field.options(context));
</script>

<!-- @req FR-1070, FR-1053 -->
<label class="latch">
  <input
    type="checkbox"
    checked={!!lists.latch}
    onchange={(e) => onchange(setLatch(control, (e.target as HTMLInputElement).checked))}
  />
  Latch: stays on until pressed again
</label>

{#each SECTIONS as { section, name } (section)}
  {const list = $derived(lists[section] ?? [])}
  <div
    class="section"
    role="group"
    aria-label={name}
    ondragover={(e) => e.preventDefault()}
    ondrop={(e) => drop(e, { section, index: list.length })}
  >
    <span class="caption">{name}</span>
    <ul>
      {#each list as action, index (index)}
        {const kind = $derived(ACTION_KINDS[action.type])}
        {const link = $derived(actionLink(action))}
        {const gone = $derived(missing(action))}
        {const session = $derived(isSessionAction(action))}
        <li ondragover={(e) => e.preventDefault()} ondrop={(e) => drop(e, { section, index })}>
          <div class="head">
            <span
              class="grip"
              role="img"
              aria-label={`Drag ${kind.name}`}
              draggable="true"
              ondragstart={(e) => start(e, { section, index })}
            >
              ⠿
            </span>
            <span class="mark" style:background={link ? targetColour(link) : "var(--line-strong)"}
            ></span>
            <strong>{kind.name}</strong>
            {#if session}
              <!-- @req FR-1262 -->
              <small class="session-mark">Session</small>
              <small>{actionName(action, show)}</small>
            {/if}
            {#if gone}
              <small class="gone">{actionName(action, show)} (missing)</small>
            {/if}
            <button
              type="button"
              class="x"
              aria-label={`Remove ${kind.name} ${actionName(action, show)}`}
              onclick={() => onchange(removeAction(control, section, index))}
            >
              ×
            </button>
          </div>
          {#each session ? [] : kind.fields as field (field.label)}
            {#if !field.when || field.when(action)}
              {#if field.input === "choice"}
                {const chosen = $derived(field.get(action))}
                {const choices = $derived(choicesOf(field))}
                <label class="field">
                  {field.label}
                  <select
                    value={chosen}
                    onchange={(e) => set(section, index, field.set(action, value(e), context))}
                  >
                    {#if !choices.some((o) => o.value === chosen)}
                      <option value={chosen}>{chosen} (missing)</option>
                    {/if}
                    {#each choices as o (o.value)}
                      <option value={o.value}>{o.label}</option>
                    {/each}
                  </select>
                </label>
              {:else if field.input === "number"}
                <label class="field">
                  {field.label}
                  <input
                    type="number"
                    class="mono"
                    min={field.min}
                    max={field.max}
                    step={field.step}
                    value={field.get(action) ?? ""}
                    onchange={(e) => set(section, index, field.set(action, numberOf(e)))}
                  />
                </label>
              {:else}
                {const ids = $derived(field.get(action))}
                <fieldset>
                  <legend>{field.label}</legend>
                  {#each choicesOf(field) as o (o.value)}
                    <label class="check">
                      <input
                        type="checkbox"
                        checked={ids.includes(Number(o.value))}
                        onchange={(e) =>
                          set(
                            section,
                            index,
                            field.set(
                              action,
                              toggled(ids, Number(o.value), (e.target as HTMLInputElement).checked),
                            ),
                          )}
                      />
                      {o.label}
                    </label>
                  {/each}
                </fieldset>
              {/if}
            {/if}
          {/each}
        </li>
      {/each}
    </ul>
    <select
      class="add"
      aria-label={`Add action to ${name}`}
      value=""
      onchange={(e) => {
        add(section, value(e));
        (e.target as HTMLSelectElement).value = "";
      }}
    >
      <option value="">+ Add action (drag to reorder)</option>
      {#each groups as group (group)}
        <optgroup label={group}>
          {#each kinds.filter(([, k]) => k.group === group) as [type, kind] (type)}
            <option value={type} disabled={!kind.make(context)}>{kind.name}</option>
          {/each}
        </optgroup>
      {/each}
    </select>
  </div>
{/each}

<!-- Linked, but nothing a button can run: a group channel from the picker. -->
{#each lists.targets ?? [] as t, i (i)}
  <small class="gone">
    {targetName(t, show)} is linked but no action runs it; use “Set channel”.
  </small>
{/each}

<style>
  .latch,
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    font-size: 13px;
    font-weight: 400;
    color: var(--text);
  }
  .section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .caption {
    font-size: var(--fs-small);
    font-weight: 600;
    color: var(--muted);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 8px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface-2);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .head strong {
    flex: 1;
    font-size: 14px;
    color: var(--text);
  }
  .grip {
    cursor: grab;
    padding: 6px 2px;
    color: var(--muted);
    touch-action: none;
  }
  .mark {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .x {
    width: 36px;
    min-width: 36px;
    height: 36px;
    min-height: 36px;
    padding: 0;
    color: var(--muted);
    font-size: 16px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--fs-small);
    font-weight: 600;
    color: var(--muted);
  }
  .field input,
  .field select {
    font-size: var(--fs);
    font-weight: 400;
  }
  fieldset {
    max-height: 160px;
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .add {
    border-style: dashed;
    border-color: var(--line-strong);
    color: var(--muted);
    font-size: var(--fs-button);
    font-weight: 400;
  }
  .session-mark {
    padding: 0 6px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    color: var(--muted);
  }
  .gone {
    font-weight: 400;
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
</style>
