<script lang="ts">
  // Position pad for the selected moving heads (US-009) and pickers for
  // named gobo, colour wheel and prism positions (US-010).
  import type { State } from "./protocol/State";
  import type { Attribute } from "./protocol/Attribute";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import { levelOf, positionMessages, slotNames } from "./lib/show";
  import { createHold } from "./lib/hold.svelte";

  let {
    show,
    selection,
    send,
  }: { show: State; selection: number[]; send: (m: ClientMessage) => void } = $props();

  const WHEELS: Attribute[] = ["Gobo", "ColorWheel", "Prism"];
  const LABELS: Partial<Record<Attribute, string>> = {
    Gobo: "Gobo",
    ColorWheel: "Colour wheel",
    Prism: "Prism",
  };

  const aimable = $derived(
    show.fixtures.some(
      (f) =>
        selection.includes(f.id) && (f.channels.includes("Pan") || f.channels.includes("Tilt")),
    ),
  );
  // @req FR-1506
  const hold = createHold();
  const pan = $derived(hold.show("Pan", levelOf(show, selection, "Pan")));
  const tilt = $derived(hold.show("Tilt", levelOf(show, selection, "Tilt")));

  function moveTo(x: number, y: number) {
    hold.move("Pan", x, () => levelOf(show, selection, "Pan"));
    hold.move("Tilt", y, () => levelOf(show, selection, "Tilt"));
    for (const message of positionMessages(selection, x, y)) send(message);
  }
  const wheels = $derived(
    WHEELS.map((attribute) => ({ attribute, names: slotNames(show, selection, attribute) })).filter(
      (w) => w.names.length > 0,
    ),
  );

  let dragging = false;

  // @req FR-036
  function aim(event: PointerEvent) {
    const pad = event.currentTarget as HTMLElement;
    const box = pad.getBoundingClientRect();
    const x = Math.min(Math.max((event.clientX - box.left) / box.width, 0), 1);
    const y = Math.min(Math.max((event.clientY - box.top) / box.height, 0), 1);
    moveTo(x * 100, (1 - y) * 100);
  }

  function down(event: PointerEvent) {
    dragging = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    aim(event);
  }

  function move(event: PointerEvent) {
    if (dragging) aim(event);
  }

  // Arrow keys move by 1 %, with Shift by 10 %.
  function key(event: KeyboardEvent) {
    const step = event.shiftKey ? 10 : 1;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, step],
      ArrowDown: [0, -step],
    };
    const delta = moves[event.key];
    if (!delta) return;
    event.preventDefault();
    const clamp = (v: number) => Math.min(Math.max(v, 0), 100);
    moveTo(clamp(pan + delta[0]), clamp(tilt + delta[1]));
  }

  // @req FR-038
  function choose(attribute: Attribute, event: Event) {
    const name = (event.target as HTMLSelectElement).value;
    if (name) send({ type: "ChooseSlot", fixtures: selection, attribute, name });
  }
</script>

{#if aimable || wheels.length > 0}
  <section>
    {#if aimable}
      <div
        class="pad"
        role="slider"
        tabindex="0"
        aria-label="Pan and tilt"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={Math.round(pan)}
        aria-valuetext={`Pan ${Math.round(pan)} %, tilt ${Math.round(tilt)} %`}
        onpointerdown={down}
        onpointermove={move}
        onpointerup={() => (dragging = false)}
        onpointercancel={() => (dragging = false)}
        onkeydown={key}
      >
        <span class="cross h" aria-hidden="true"></span>
        <span class="cross v" aria-hidden="true"></span>
        <span class="dot" style:left={`${pan}%`} style:top={`${100 - tilt}%`} aria-hidden="true"
        ></span>
      </div>
      <p class="hint">Pan {Math.round(pan)} % · Tilt {Math.round(tilt)} %</p>
    {/if}
    {#each wheels as wheel (wheel.attribute)}
      <label class="wheel">
        <span>{LABELS[wheel.attribute]}</span>
        <select onchange={(e) => choose(wheel.attribute, e)}>
          <option value="">choose …</option>
          {#each wheel.names as name (name)}
            <option value={name}>{name}</option>
          {/each}
        </select>
      </label>
    {/each}
  </section>
{:else}
  <p class="empty">Select fixtures with pan and tilt, or with colour or gobo wheels.</p>
{/if}

<style>
  .pad {
    position: relative;
    width: 100%;
    max-width: 18rem;
    aspect-ratio: 1;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface);
    touch-action: none;
    cursor: crosshair;
  }
  .pad:focus-visible {
    outline: 2px solid var(--accent);
  }
  .cross {
    position: absolute;
    background: var(--line-strong);
    opacity: 0.5;
  }
  .cross.h {
    left: 0;
    right: 0;
    top: 50%;
    height: 1px;
  }
  .cross.v {
    top: 0;
    bottom: 0;
    left: 50%;
    width: 1px;
  }
  .dot {
    position: absolute;
    width: 1rem;
    height: 1rem;
    margin: -0.5rem 0 0 -0.5rem;
    border-radius: 50%;
    background: var(--accent);
    pointer-events: none;
  }
  .wheel {
    display: flex;
    gap: var(--gap);
    align-items: center;
    margin-top: var(--gap);
  }
  .wheel span {
    min-width: 7rem;
  }
</style>
