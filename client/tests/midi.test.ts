import { describe, expect, it } from "vitest";
import type { Animation } from "../src/protocol/Animation";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { Link } from "../src/protocol/Link";
import type { MidiLink } from "../src/protocol/MidiLink";
import type { State } from "../src/protocol/State";
import { pressMessages } from "../src/lib/controls";
import {
  MidiRouter,
  inputName,
  levelOf,
  openMidi,
  parseMidi,
  type MidiAccess,
  type MidiPort,
} from "../src/lib/midi";

function show(patch: Partial<State> = {}): State {
  return {
    fixture_types: [],
    fixtures: [],
    universes: [],
    scenes: [{ name: "Warm wash", fade_ms: 0, values: [] }],
    groups: [{ name: "Front", fixtures: [1, 2] }],
    palettes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    blackout: false,
    frozen: false,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    located: [],
    layouts: [],
    grand_master: 100,
    ...patch,
  } as State;
}

const DEVICE = "nanoKONTROL2";

/** Note on, note off and control change on channel 1. */
const noteOn = (n: number, velocity = 100) => [0x90, n, velocity];
const noteOff = (n: number) => [0x80, n, 0];
const cc = (n: number, value: number) => [0xb0, n, value];

function note(number: number, link: MidiLink["link"]): MidiLink {
  return { input: { device: DEVICE, kind: "Note", channel: 1, number }, link };
}
function control(number: number, link: MidiLink["link"]): MidiLink {
  return { input: { device: DEVICE, kind: "ControlChange", channel: 1, number }, link };
}

function router(state: State) {
  const sent: ClientMessage[] = [];
  const r = new MidiRouter((m) => sent.push(m));
  r.update(state, []);
  return { r, sent };
}

const chase: Animation = {
  name: "Chase",
  target: { type: "Group", name: "Front" },
  pattern: { type: "Shape", attribute: "Intensity", shape: "Sine" },
  size: 100,
  cycle: { secs: 2, nanos: 0 },
  offset: 0,
  spread: "Even",
  layer: "Relative",
  fade_in: { secs: 0, nanos: 500_000_000 },
  fade_out: { secs: 0, nanos: 500_000_000 },
} as unknown as Animation;

describe("MIDI messages", () => {
  // @req FR-031, FR-032
  it("reads note on, note off, note on with velocity 0 and control change with their channel", () => {
    expect(parseMidi(noteOn(41))).toEqual({ kind: "Note", channel: 1, number: 41, value: 100 });
    expect(parseMidi([0x93, 41, 0])).toEqual({ kind: "Note", channel: 4, number: 41, value: 0 });
    expect(parseMidi(noteOff(41))).toEqual({ kind: "Note", channel: 1, number: 41, value: 0 });
    expect(parseMidi([0xbf, 7, 127])).toEqual({
      kind: "ControlChange",
      channel: 16,
      number: 7,
      value: 127,
    });
  });

  // @req FR-032
  it("ignores clock, pitch bend, program change and short messages", () => {
    expect(parseMidi([0xf8])).toBeNull();
    expect(parseMidi([0xe0, 0, 64])).toBeNull();
    expect(parseMidi([0xc0, 5])).toBeNull();
    expect(parseMidi(null)).toBeNull();
  });

  // @req FR-032
  it("takes 0 to 127 as 0 to 100 percent", () => {
    expect(levelOf(0)).toBe(0);
    expect(levelOf(127)).toBe(100);
    expect(levelOf(64)).toBeCloseTo(50.4, 1);
  });

  it("names an input by controller, note or controller number and channel", () => {
    expect(inputName(control(7, { type: "Blackout" }).input)).toBe("nanoKONTROL2 · CC 7 · ch 1");
  });
});

describe("assigning a MIDI control (US-013)", () => {
  // @req US-013, FR-031
  it("links the next pressed button to the function being assigned and does not run it", () => {
    const { r, sent } = router(show());
    r.assign({ type: "Blackout" });

    r.receive(DEVICE, noteOn(41));
    r.receive(DEVICE, noteOff(41));

    expect(sent).toEqual([{ type: "SetMidiLink", link: note(41, { type: "Blackout" }) }]);
    expect(r.assigning).toBeNull();
  });

  // @req US-013, FR-031
  it("links a moved fader with its controller number and channel", () => {
    const { r, sent } = router(show());
    const front = { type: "Attribute", attribute: "Intensity", group: "Front" } as const;
    r.assign(front);

    r.receive(DEVICE, [0xb2, 3, 90]);

    expect(sent).toEqual([
      {
        type: "SetMidiLink",
        link: {
          input: { device: DEVICE, kind: "ControlChange", channel: 3, number: 3 },
          link: front,
        },
      },
    ]);
  });

  // @req FR-031
  it("stops assigning when it is cancelled", () => {
    const { r, sent } = router(show());
    r.assign({ type: "Freeze" });
    r.assign(null);

    r.receive(DEVICE, noteOn(41));

    expect(sent).toEqual([]);
  });
});

describe("acting on MIDI input (US-013)", () => {
  // @req US-013, FR-032
  it("switches blackout with a linked button, on the press only", () => {
    const { r, sent } = router(show({ midi_links: [note(41, { type: "Blackout" })] }));

    r.receive(DEVICE, noteOn(41));
    r.receive(DEVICE, noteOff(41));

    expect(sent).toEqual([{ type: "SetBlackout", active: true }]);
  });

  // @req US-013, FR-032
  it("sets the intensity of a group to the value of a linked fader", () => {
    const front = { type: "Attribute", attribute: "Intensity", group: "Front" } as const;
    const { r, sent } = router(show({ midi_links: [control(0, front)] }));

    r.receive(DEVICE, cc(0, 127));
    r.receive(DEVICE, cc(0, 0));

    expect(sent).toMatchObject([
      { type: "SetGroup", group: "Front", attribute: "Intensity", level: 100 },
      { type: "SetGroup", group: "Front", attribute: "Intensity", level: 0 },
    ]);
  });

  // @req FR-032
  it("recalls a scene with a note and fades it with a control change", () => {
    const scene = { type: "Scene", name: "Warm wash" } as const;
    const { r, sent } = router(show({ midi_links: [note(1, scene), control(1, scene)] }));

    r.receive(DEVICE, noteOn(1));
    r.receive(DEVICE, cc(1, 127));

    expect(sent).toEqual([
      { type: "RecallScene", name: "Warm wash" },
      { type: "SetSceneFader", name: "Warm wash", level: 100 },
    ]);
  });

  // @req US-013, FR-032
  it("changes nothing for a button without a link or from another controller", () => {
    const { r, sent } = router(show({ midi_links: [note(41, { type: "Blackout" })] }));

    r.receive(DEVICE, noteOn(42));
    r.receive("APC mini", noteOn(41));
    r.receive(DEVICE, [0x91, 41, 100]);

    expect(sent).toEqual([]);
  });
});

describe("flash with a MIDI button (US-092)", () => {
  const flash: Extract<Link, { type: "Flash" }> = {
    type: "Flash",
    target: { type: "Fixtures", fixtures: [1, 2] },
  };

  // @req US-092, FR-213
  it("flashes while the button is held and ends the flash when it is let go", () => {
    const { r, sent } = router(show({ midi_links: [note(36, flash)] }));

    r.receive(DEVICE, noteOn(36));
    r.receive(DEVICE, noteOff(36));

    expect(sent).toEqual([
      { type: "PressFlash", target: flash.target },
      { type: "ReleaseFlash", target: flash.target },
    ]);
  });

  // @req FR-213
  it("holds a flash on a button that sends control change 127 and 0", () => {
    const { r, sent } = router(show({ midi_links: [control(36, flash)] }));

    r.receive(DEVICE, cc(36, 127));
    r.receive(DEVICE, cc(36, 127));
    r.receive(DEVICE, cc(36, 0));

    expect(sent.map((m) => m.type)).toEqual(["PressFlash", "ReleaseFlash"]);
  });

  // @req US-092, FR-213
  it("changes nothing for a flash of a scene that has been deleted", () => {
    const gone = { type: "Flash", target: { type: "Scene", name: "Gone" } } as const;
    const { r, sent } = router(show({ midi_links: [note(36, gone)] }));

    r.receive(DEVICE, noteOn(36));
    r.receive(DEVICE, noteOff(36));

    expect(sent).toEqual([]);
  });
});

describe("start and stop an animation from a control (US-014)", () => {
  const link = { type: "Animation", name: "Chase", animation: chase } as const;
  const button: Control = {
    name: "Chase",
    kind: "Button",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    targets: [link],
  };

  // @req US-014, FR-228
  it("starts a stopped animation when its button is pressed and stops it when it runs", () => {
    expect(pressMessages(button, show(), [])).toEqual([
      { type: "StartAnimation", animation: chase },
    ]);
    expect(pressMessages(button, show({ animations: [chase] }), [])).toEqual([
      { type: "StopAnimation", name: "Chase" },
    ]);
  });

  // @req FR-228, FR-032
  it("starts and stops the animation with a linked MIDI button too", () => {
    const stopped = router(show({ midi_links: [note(5, link)] }));
    stopped.r.receive(DEVICE, noteOn(5));
    const running = router(show({ midi_links: [note(5, link)], animations: [chase] }));
    running.r.receive(DEVICE, noteOn(5));

    expect(stopped.sent).toEqual([{ type: "StartAnimation", animation: chase }]);
    expect(running.sent).toEqual([{ type: "StopAnimation", name: "Chase" }]);
  });
});

/** A MIDI access object as the browser gives it, with ports that can be added. */
function access(...names: string[]) {
  const ports = new Map<string, MidiPort>();
  const add = (id: string, name: string) =>
    ports.set(id, { id, name, state: "connected", onmidimessage: null });
  names.forEach((name, i) => add(`port-${i}`, name));
  const a: MidiAccess = {
    inputs: { forEach: (fn) => ports.forEach((p) => fn(p)) },
    onstatechange: null,
  };
  const play = (id: string, data: number[]) =>
    ports.get(id)?.onmidimessage?.({ data: new Uint8Array(data) });
  return { a, ports, add, play };
}

describe("reconnecting a MIDI controller (US-013)", () => {
  // @req US-013, FR-033
  it("reads a controller that is plugged in again and keeps its links", () => {
    const { r, sent } = router(show({ midi_links: [note(41, { type: "Blackout" })] }));
    const midi = access(DEVICE);
    r.attach(midi.a);
    midi.play("port-0", noteOn(41));

    // Unplugged and plugged in again: the browser gives the port a new ID.
    midi.ports.delete("port-0");
    midi.a.onstatechange?.({ port: { type: "input" } });
    midi.add("port-9", DEVICE);
    midi.a.onstatechange?.({ port: { type: "input" } });
    midi.play("port-9", noteOn(41));

    expect(sent).toEqual([
      { type: "SetBlackout", active: true },
      { type: "SetBlackout", active: true },
    ]);
    expect(r.devices()).toEqual([DEVICE]);
  });

  // @req FR-033
  it("acts on the links of the show as it is now", () => {
    const { r, sent } = router(show());
    const midi = access(DEVICE);
    r.attach(midi.a);
    midi.play("port-0", noteOn(41));
    midi.play("port-0", noteOff(41));

    r.update(show({ midi_links: [note(41, { type: "Freeze" })] }), []);
    midi.play("port-0", noteOn(41));

    expect(sent).toEqual([{ type: "SetFreeze", active: true }]);
  });

  // @req FR-031
  it("says so when the browser has no MIDI or refuses it", async () => {
    const r = new MidiRouter(() => {});
    expect(await openMidi({}, r)).toMatch(/no MIDI/);
    expect(await openMidi({ requestMIDIAccess: () => Promise.reject(new Error("no")) }, r)).toMatch(
      /refused/,
    );
    const midi = access(DEVICE);
    expect(await openMidi({ requestMIDIAccess: () => Promise.resolve(midi.a) }, r)).toBeNull();
    expect(r.devices()).toEqual([DEVICE]);
  });
});
