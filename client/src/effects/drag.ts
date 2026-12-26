// What is being dragged in the editor: a lane's port, the port of a setting
// that reads a lane, or a step.
export type Drag =
  { lane: string } | { step: number; setting: string } | { move: number } | undefined;
