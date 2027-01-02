// @req FR-1635
export const controlNames = ["Grand master", "Blackout", "Freeze"] as const;
export const modes = ["Always", "Auto", "Hidden"] as const;
type Mode = (typeof modes)[number];
const key = "dmx-studio.phone.controls";

function preferences(): Mode[] {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? "[]");
    return controlNames.map((_, i) => (modes.includes(saved[i]) ? saved[i] : "Always"));
  } catch {
    return controlNames.map(() => "Always");
  }
}

export class PhoneBar {
  settings = $state(preferences());
  idle = $state(false);
  expanded = $state(false);
  visible = $derived(
    this.settings.map(
      (mode) => this.expanded || mode === "Always" || (mode === "Auto" && !this.idle),
    ),
  );
  timer?: ReturnType<typeof setTimeout>;
  change(index: number, mode: Mode) {
    this.settings[index] = mode;
    try {
      localStorage.setItem(key, JSON.stringify(this.settings));
    } catch {
      /* Session only. */
    }
    this.expanded = false;
    this.idle = false;
    this.activity();
  }
  restore() {
    this.expanded = true;
    this.activity();
  }
  activity() {
    clearTimeout(this.timer);
    if (!this.expanded && (this.idle || !this.settings.includes("Auto"))) return;
    this.timer = setTimeout(() => {
      this.idle = true;
      this.expanded = false;
    }, 5000);
  }
}
