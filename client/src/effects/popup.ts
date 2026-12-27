// The panel open on a row of the effect list, and what is being dragged.

export type Popup =
  | { kind: "targets" }
  | { kind: "cell"; lane: string; column?: string | undefined; scope?: string }
  | { kind: "input"; input: string }
  | { kind: "order"; fixture?: number | undefined }
  | { kind: "menu" };

export type RowDrag =
  | { kind: "target"; target: import("../protocol/EffectTarget").EffectTarget; label: string }
  | { kind: "column"; name: string; fixture: number }
  | undefined;
