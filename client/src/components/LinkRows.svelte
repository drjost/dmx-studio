<script lang="ts">
  // The rows of one list of the Link panel (FR-1220 to FR-1245): per target
  // what the control drives on it, each row with its send amount, Duplicate and
  // Remove. A target of positions or a colour picker has a fixed meaning, one
  // of an XY pad or colour mixer may be left without rows. The server changes
  // the rows.
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { Layout } from "../protocol/Layout";
  import type { Link } from "../protocol/Link";
  import type { LinkRow } from "../protocol/LinkRow";
  import type { RowDrive } from "../protocol/RowDrive";
  import type { State } from "../protocol/State";
  import { inputControlNames } from "../lib/controlname";
  import { connectionText } from "../lib/effects";
  import { targetColour, typeName } from "../lib/livecard";
  import { isOutputControl, outputName, outputsOf } from "../lib/rows";
  import type { RowOutput } from "../protocol/RowOutput";
  import {
    channelFunction,
    driveName,
    fedInputNames,
    leftAloneText,
    nextDrive,
    rowChoices,
    targetGroups,
    type TargetList,
  } from "../lib/linkpanel";

  let {
    layout,
    control,
    show,
    list,
    send,
    fixed = null,
    onremove,
  }: {
    layout: Layout;
    control: Control;
    show: State;
    list: TargetList;
    send: (message: ClientMessage) => void;
    /** What a target of positions or a colour picker is driven with. */
    fixed?: string | null;
    /** Removes a target that has no rows or a fixed meaning. */
    onremove?: (target: Link) => void;
  } = $props();

  const groups = $derived(targetGroups(control, show, list));
  const at = (index: number) => ({ layout: layout.name, control: control.name, index });

  /** The source an input had before a row here took it, by control and input (FR-1232). */
  let replaced: Record<string, string> = $state({});
  const inputKey = (instance: string, input: string) => `${control.name}|${instance}|${input}`;

  // @req FR-1232
  function remember(row: LinkRow, drive: RowDrive | undefined) {
    if (row.target.type !== "Effect" || (drive?.to !== "Input" && drive?.to !== "Feed")) return;
    const name = row.target.name;
    const instance = show.effects?.instances?.find((i) => i.name === name);
    const connection = instance?.inputs?.[drive.name];
    if (connection?.from === "Control" && connection.control === control.name) return;
    const unset = show.effects?.definitions
      ?.find((d) => d.name === instance?.definition)
      ?.inputs.find((i) => i.name === drive.name)?.default;
    replaced[inputKey(name, drive.name)] = connectionText(
      connection,
      unset ?? 0,
      inputControlNames(show),
    );
  }
  const before = (row: LinkRow) =>
    row.target.type === "Effect" && (row.drive.to === "Input" || row.drive.to === "Feed")
      ? replaced[inputKey(row.target.name, row.drive.name)]
      : undefined;

  /** The channel rows that had Channel value while this panel is open (Q-633). */
  const hadChannelValue: Record<string, boolean> = $state({});
  const channelKey = (row: LinkRow) => `${control.name}|${JSON.stringify(row.target)}`;
  $effect(() => {
    for (const row of control.rows ?? []) {
      if (row.drive.to === "ChannelValue") hadChannelValue[channelKey(row)] = true;
    }
  });
  // @req FR-1230
  const turnedBack = (row: LinkRow) =>
    row.drive.to === "Value" && (control.rows?.length ?? 0) > 1 && hadChannelValue[channelKey(row)];

  function choose(event: Event, index: number, row: LinkRow, current: number) {
    const select = event.target as HTMLSelectElement;
    const drive = rowChoices(show, control, row)[Number(select.value)]?.drive;
    // The server may refuse; the choice follows what it sends back.
    select.value = String(current);
    if (!drive) return;
    remember(row, drive);
    send({ type: "SetRow", ...at(index), row: { ...row, drive } });
  }

  // @req FR-1241: the server may refuse; the choice follows what it sends back.
  function chooseOutput(event: Event, index: number, row: LinkRow) {
    const select = event.target as HTMLSelectElement;
    const { drive } = row;
    if (drive.to !== "Output" && drive.to !== "Feed") return;
    const output = select.value as RowOutput;
    select.value = drive.output;
    send({ type: "SetRow", ...at(index), row: { ...row, drive: { ...drive, output } } });
  }

  const outputs = (current: RowOutput) => {
    const found = outputsOf(control);
    return found.includes(current) ? found : [current, ...found];
  };

  // @req FR-1530: only operator-given input names are shortened in the row.
  const choiceText = (drive: RowDrive, full: string) =>
    (drive.to === "Input" || drive.to === "Feed") && full.length > 22
      ? `${full.slice(0, 21)}…`
      : full;

  function amount(event: Event, index: number, row: LinkRow) {
    const input = event.target as HTMLInputElement;
    const value = Math.min(100, Math.max(0, Number(input.value) || 0));
    input.value = String(value);
    send({ type: "SetRow", ...at(index), row: { ...row, send: value } });
  }

  function duplicate(index: number, row: LinkRow) {
    remember(row, nextDrive(show, control, row));
    send({ type: "DuplicateRow", ...at(index) });
  }
</script>

<!-- @req FR-1220, FR-1224, FR-1234, FR-1239, FR-1242, FR-1245 -->
{#each groups as g (JSON.stringify(g.target))}
  <div class="target" role="group" aria-label={g.name}>
    <div class="head">
      <span class="mark" style:background={targetColour(g.target)}></span>
      <strong title={g.name}>{g.name}</strong>
      <small>{g.target.type === "Group" ? "Group" : typeName(g.target)}</small>
      {#if fixed || g.rows.length === 0}
        <button
          type="button"
          class="plain act"
          aria-label={`Remove ${g.name}`}
          title="Remove"
          onclick={() => onremove?.(g.target)}
        >
          ×
        </button>
      {/if}
    </div>
    {#if fixed}
      <!-- @req FR-1242 -->
      <span class="meaning">{fixed}</span>
    {:else if g.rows.length === 0}
      <!-- @req FR-1522, FR-1470 -->
      <p class="note">
        {isOutputControl(control) &&
        g.target.type === "Effect" &&
        show.effects?.instances?.some((i) => i.name === (g.target as { name: string }).name) &&
        fedInputNames(show, g.target.name).length === 0
          ? "No inputs to feed"
          : "No row: nothing of this target is driven."}
      </p>
    {/if}
    {#each g.rows as { row, index } (index)}
      {const choices = $derived(rowChoices(show, control, row))}
      {const current = $derived(
        choices.findIndex((c) => JSON.stringify(c.drive) === JSON.stringify(row.drive)),
      )}
      {const reduced = $derived((row.send ?? 100) < 100)}
      {const channel = $derived(row.drive.to === "Value" || row.drive.to === "ChannelValue")}
      {const operatorName = $derived(row.drive.to === "Input" || row.drive.to === "Feed")}
      {const name = $derived(
        `${g.name} · ${
          row.drive.to === "Output" || row.drive.to === "Feed"
            ? driveName(row.drive)
            : (choices[current]?.text ?? "")
        }`,
      )}
      <!-- @req FR-1530 -->
      <div class="line">
        <!-- @req FR-1230: the function of a channel stands where an attribute is chosen. -->
        {#if channel}
          <span class="function">{channelFunction(show, row.target)}</span>
        {/if}
        <!-- @req FR-1239, FR-1241, FR-1522 -->
        {#if row.drive.to === "Output" || row.drive.to === "Feed"}
          <select
            class="output"
            aria-label={`Output of ${name}`}
            value={row.drive.output}
            onchange={(e) => chooseOutput(e, index, row)}
          >
            {#each outputs(row.drive.output) as o (o)}
              <option value={o}>{outputName(o)}</option>
            {/each}
          </select>
          <span aria-hidden="true">→</span>
        {/if}
        <!-- @req FR-1222, FR-1231, FR-1232, FR-1470 -->
        <select
          class="drive"
          aria-label={`Row of ${name}`}
          title={choices[current]?.text ?? ""}
          style:min-width={operatorName
            ? undefined
            : `${Math.min(19, (choices[current]?.text.length ?? 5) + 2)}ch`}
          value={String(current)}
          onchange={(e) => choose(e, index, row, current)}
        >
          {#each choices as c, i (i)}
            {#if c.drive.to === "GroupMaster"}
              <option disabled value="">──────────</option>
            {/if}
            <option value={String(i)}>{choiceText(c.drive, c.text)}</option>
          {/each}
        </select>
        <!-- @req FR-1227, FR-1470 -->
        {#if row.drive.to !== "ChannelValue"}
          <label class={["send", { reduced }]} title="Send amount">
            <input
              type="number"
              class="mono"
              min="0"
              max="100"
              step="5"
              value={row.send ?? 100}
              aria-label={`Send for ${name}`}
              onchange={(e) => amount(e, index, row)}
            />
            %
          </label>
        {/if}
        <!-- @req FR-1225 -->
        <button
          type="button"
          class="plain act"
          aria-label={`Duplicate ${name}`}
          title="Duplicate"
          disabled={nextDrive(show, control, row) === undefined}
          onclick={() => duplicate(index, row)}
        >
          ⧉
        </button>
        <!-- @req FR-1226 -->
        <button
          type="button"
          class="plain act"
          aria-label={`Remove ${name}`}
          title="Remove"
          onclick={() => send({ type: "RemoveRow", ...at(index) })}
        >
          ×
        </button>
      </div>
      <!-- @req FR-1223 -->
      {#if leftAloneText(show, control, row)}
        <p class="warnline">{leftAloneText(show, control, row)}</p>
      {/if}
      {#if before(row)}
        <p class="note">Takes the place of: {before(row)}</p>
      {/if}
      {#if turnedBack(row)}
        <p class="note">Turned back to Value: a channel value needs to be the only row.</p>
      {/if}
    {/each}
  </div>
{/each}

<style>
  .target {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 4px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface-2);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    white-space: nowrap;
  }
  .head strong {
    font-size: 14px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    margin-left: auto;
    flex: none;
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .mark {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .line {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 2px;
    min-width: 0;
    white-space: nowrap;
  }
  .output {
    min-height: 30px;
    width: 42px;
    flex: none;
    padding: 0 2px;
    appearance: none;
    font-size: 12px;
  }
  .meaning {
    font-size: 13px;
    color: var(--muted);
  }
  .function {
    flex: none;
    font-size: 12px;
    font-weight: 600;
  }
  /* @req FR-1530: system choices keep their whole name; operator names use the tooltip. */
  .drive {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 30px;
    font-size: 12px;
  }
  .send {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 2px;
    white-space: nowrap;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
  }
  /* @req FR-1530: "100" in full; the spin buttons would take its room (arrow keys still step). */
  .send input {
    width: 36px;
    min-height: 30px;
    box-sizing: border-box;
    padding: 0 4px;
    font-size: 12px;
    text-align: right;
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .send input::-webkit-inner-spin-button,
  .send input::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
  .send.reduced,
  .send.reduced input {
    color: var(--warn);
  }
  .send.reduced input {
    border-color: var(--warn);
  }
  .act {
    width: 24px;
    min-width: 24px;
    min-height: 30px;
    padding: 0;
    color: var(--muted);
    font-size: 16px;
  }
  .warnline,
  .note {
    margin: 0;
    font-size: var(--fs-small);
    line-height: 1.4;
  }
  .warnline {
    color: var(--warn-text);
  }
  .note {
    color: var(--muted);
  }
</style>
