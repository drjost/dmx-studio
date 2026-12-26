<script lang="ts">
  // One instance of a definition (FR-813, FR-960, FR-961): the group it acts across,
  // what each input is connected to and what each output drives.
  import Dialog from "./Dialog.svelte";
  import {
    FLASH_WARNING,
    buttonNames,
    faderNames,
    linkSwitch,
    makeControls,
    targetsOfGroup,
    instanceGroup,
    outputOf,
    withOutput,
    withFade,
  } from "../lib/effects";
  import type { ScreenContext } from "../screens/context";
  import type { EffectConnection } from "../protocol/EffectConnection";
  import type { EffectDefinition } from "../protocol/EffectDefinition";
  import type { EffectInstance } from "../protocol/EffectInstance";

  let {
    ctx,
    definition,
    instance,
    close,
  }: {
    ctx: ScreenContext;
    definition: EffectDefinition;
    instance: EffectInstance;
    close: () => void;
  } = $props();

  const show = $derived(ctx.show);
  // @req FR-838
  const flashing = $derived(show.flashing_effects?.includes(instance.name) ?? false);

  // @req FR-824
  let made = $state("");
  function controls() {
    const messages = makeControls(show, instance.name);
    for (const message of messages) {
      ctx.send(message);
      if (message.type === "SetLayout") made = message.layout.pages.at(-1)?.name ?? "";
    }
  }
  const save = (next: EffectInstance) => ctx.send({ type: "SetEffectInstance", instance: next });

  function setGroup(group: string) {
    // What the old group's channels were connected to does not carry over.
    save({ ...instance, targets: [{ type: "Group", group }], order: [], channels: {} });
  }

  // The choices of an input, as the text of a connection.
  const sources = $derived([
    ...faderNames(show).map((control) => ({
      label: `Control ${control}`,
      value: { from: "Control", control } as EffectConnection,
    })),
    ...show.groups.flatMap((g) =>
      (g.channels ?? []).map((c) => ({
        label: `${g.name} › ${c.name}`,
        value: { from: "GroupChannel", group: g.name, channel: c.name } as EffectConnection,
      })),
    ),
    ...(show.effects?.instances ?? [])
      .filter((other) => other.name !== instance.name)
      .flatMap((other) =>
        (show.effects?.definitions?.find((d) => d.name === other.definition)?.outputs ?? []).map(
          (o) => ({
            label: `${other.name} › ${o.name}`,
            value: { from: "Output", instance: other.name, output: o.name } as EffectConnection,
          }),
        ),
      ),
  ]);
  // @req FR-846
  const buttons = $derived(
    buttonNames(show).map((control) => ({
      label: `Button ${control}`,
      value: { from: "Control", control } as EffectConnection,
    })),
  );
  /** The sources of an input: a Switch also takes a button. */
  const sourcesOf = (kind: string) => (kind === "Switch" ? [...sources, ...buttons] : sources);
  const group = $derived(instanceGroup(instance));
  const targets = $derived(targetsOfGroup(show, group));

  function setInput(name: string, value: EffectConnection | undefined) {
    const inputs = { ...instance.inputs };
    if (value) inputs[name] = value;
    else delete inputs[name];
    save({ ...instance, inputs });
  }
  // @req FR-846
  function choose(name: string, value: EffectConnection | undefined) {
    if (value?.from === "Control" && buttonNames(show).includes(value.control)) {
      for (const m of linkSwitch(show, value.control, instance.name, name)) ctx.send(m);
    } else setInput(name, value);
  }
  function setOutput(name: string, text: string) {
    save(withOutput(show, instance, name, text ? JSON.parse(text) : undefined));
  }
  /** The choice of an output, as the text of a channel of the group. */
  function outputText(name: string): string {
    const channel = outputOf(show, instance, name);
    const found = targets.find((t) => same(t.target, channel));
    return found ? JSON.stringify(found.target) : "";
  }
  const sourceText = (c: EffectConnection | undefined) =>
    c === undefined ? "" : c.from === "Fixed" ? "fixed" : JSON.stringify(c);
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
</script>

<!-- @req FR-813, FR-960, FR-961 -->
<Dialog title={instance.name} {close}>
  {#if flashing}
    <p class="flash" role="alert">⚠ {FLASH_WARNING}</p>
  {/if}
  <label class="line">
    <span>Group it acts across</span>
    <select class="fx-field" value={group} onchange={(e) => setGroup(e.currentTarget.value)}>
      {#each show.groups as group (group.name)}
        <option value={group.name}>{group.name}</option>
      {/each}
    </select>
  </label>

  <!-- @req FR-818 -->
  <label class="line">
    <span>Fade (ms)</span>
    <input
      class="fx-field number"
      type="number"
      min="0"
      step="100"
      value={instance.fade_ms ?? 0}
      onchange={(e) => save(withFade(instance, e.currentTarget.value))}
    />
  </label>

  <div class="fx-lb">Inputs</div>
  {#each definition.inputs.filter((i) => !i.builtin) as input (input.name)}
    {const connection = $derived(instance.inputs?.[input.name])}
    {const choices = $derived(sourcesOf(input.kind.type))}
    <div class="line">
      <span>{input.name}</span>
      <select
        class="fx-field"
        aria-label={`Source of input ${input.name}`}
        value={connection && connection.from !== "Fixed"
          ? String(choices.findIndex((s) => same(s.value, connection)))
          : sourceText(connection)}
        onchange={(e) => {
          const v = e.currentTarget.value;
          if (v === "") setInput(input.name, undefined);
          else if (v === "fixed") setInput(input.name, { from: "Fixed", value: input.default });
          else choose(input.name, choices[Number(v)]?.value);
        }}
      >
        <option value="">default {input.default}</option>
        <option value="fixed">fixed value</option>
        {#each choices as source, i (source.label)}
          <option value={String(i)}>{source.label}</option>
        {/each}
      </select>
      {#if connection?.from === "Fixed"}
        <input
          class="fx-field number"
          type="number"
          step="any"
          value={connection.value}
          aria-label={`Value of input ${input.name}`}
          onchange={(e) =>
            setInput(input.name, { from: "Fixed", value: Number(e.currentTarget.value) })}
        />
      {/if}
    </div>
  {:else}
    <p class="none">No inputs to connect.</p>
  {/each}

  <div class="fx-lb">Outputs</div>
  {#each definition.outputs as output (output.name)}
    <label class="line">
      <span>{output.name}{output.lane === null ? " (unset)" : ""} →</span>
      <select
        class="fx-field"
        value={outputText(output.name)}
        onchange={(e) => setOutput(output.name, e.currentTarget.value)}
      >
        <option value="">nothing</option>
        {#each targets as t (t.label)}
          <option value={JSON.stringify(t.target)}>{group} · {t.label}</option>
        {/each}
      </select>
    </label>
  {:else}
    <p class="none">The effect publishes nothing yet.</p>
  {/each}

  <div class="fx-row">
    <button
      type="button"
      class="danger"
      onclick={() => {
        ctx.send({ type: "RemoveEffectInstance", name: instance.name });
        close();
      }}
    >
      Remove instance
    </button>
    <!-- @req FR-824 -->
    <button type="button" onclick={controls}>Make controls</button>
    {#if made}
      <span class="none" role="status">Page “{made}” added to Live.</span>
    {/if}
    <span class="fx-grow"></span>
    <button type="button" onclick={close}>Done</button>
  </div>
</Dialog>

<style>
  .line {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }
  .line > span {
    flex: 0 0 150px;
    color: var(--muted);
  }
  .line select {
    flex: 1;
    min-width: 0;
  }
  .flash {
    margin: 0;
    font-size: 12px;
    color: var(--warn-text);
  }
  .number {
    width: 90px;
  }
  .none {
    margin: 0;
    color: var(--faint);
    font-size: 12px;
  }
</style>
