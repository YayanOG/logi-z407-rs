import type { DialMode } from "../types";

export interface DialOptions {
  onStep: (mode: DialMode, direction: "up" | "down") => void;
  onModeChange: (mode: DialMode) => void;
}

const STEP_ANGLE_DEG = 16;
const MIN_DISPATCH_INTERVAL_MS = 85;

export class RotaryDial {
  readonly element: HTMLElement;
  private mode: DialMode = "volume";
  private angleDeg = 0;
  private lastPointerAngle: number | null = null;
  private pendingAngle = 0;
  private lastDispatchAt = 0;
  private readonly rotor: HTMLElement;
  private readonly modeLabel: HTMLElement;
  private readonly ring: HTMLElement;
  private readonly volBtn: HTMLButtonElement;
  private readonly bassBtn: HTMLButtonElement;
  private readonly readout: HTMLElement;
  private readonly options: DialOptions;

  constructor(options: DialOptions) {
    this.options = options;

    this.element = document.createElement("section");
    this.element.className = "panel dial-panel";
    this.element.setAttribute("aria-label", "Rotary volume and bass controller");

    const modeSwitch = document.createElement("div");
    modeSwitch.className = "segmented-control";
    modeSwitch.setAttribute("role", "tablist");
    modeSwitch.setAttribute("aria-label", "Dial mode");

    this.volBtn = document.createElement("button");
    this.volBtn.type = "button";
    this.volBtn.className = "seg-btn active";
    this.volBtn.textContent = "Volume";
    this.volBtn.setAttribute("role", "tab");
    this.volBtn.setAttribute("aria-selected", "true");
    this.volBtn.addEventListener("click", () => this.setMode("volume"));

    this.bassBtn = document.createElement("button");
    this.bassBtn.type = "button";
    this.bassBtn.className = "seg-btn";
    this.bassBtn.textContent = "Bass";
    this.bassBtn.setAttribute("role", "tab");
    this.bassBtn.setAttribute("aria-selected", "false");
    this.bassBtn.addEventListener("click", () => this.setMode("bass"));

    modeSwitch.append(this.volBtn, this.bassBtn);

    const dialStage = document.createElement("div");
    dialStage.className = "dial-stage";

    const downBtn = document.createElement("button");
    downBtn.type = "button";
    downBtn.className = "step-btn";
    downBtn.textContent = "−";
    downBtn.setAttribute("aria-label", "Decrease");
    downBtn.addEventListener("click", () => this.nudge("down"));

    this.ring = document.createElement("div");
    this.ring.className = "dial-ring";
    this.ring.tabIndex = 0;
    this.ring.setAttribute("role", "slider");
    this.ring.setAttribute("aria-label", "Volume rotary dial");
    this.ring.setAttribute("aria-valuemin", "-100");
    this.ring.setAttribute("aria-valuemax", "100");
    this.ring.setAttribute("aria-valuenow", "0");
    this.ring.setAttribute("aria-valuetext", "Relative step dial");

    this.rotor = document.createElement("div");
    this.rotor.className = "dial-rotor";

    const notch = document.createElement("div");
    notch.className = "dial-notch";
    const cap = document.createElement("div");
    cap.className = "dial-cap";

    this.modeLabel = document.createElement("span");
    this.modeLabel.className = "dial-label";
    this.modeLabel.textContent = "VOL";

    this.readout = document.createElement("span");
    this.readout.className = "dial-hint";
    this.readout.textContent = "Drag or scroll";

    cap.append(this.modeLabel, this.readout);
    this.rotor.append(notch);
    this.ring.append(this.rotor, cap);

    const upBtn = document.createElement("button");
    upBtn.type = "button";
    upBtn.className = "step-btn";
    upBtn.textContent = "+";
    upBtn.setAttribute("aria-label", "Increase");
    upBtn.addEventListener("click", () => this.nudge("up"));

    dialStage.append(downBtn, this.ring, upBtn);
    this.element.append(modeSwitch, dialStage);

    this.bindPointerEvents();
    this.bindKeyboardAndWheel();
  }

  getMode(): DialMode {
    return this.mode;
  }

  setMode(mode: DialMode): void {
    this.mode = mode;
    const isBass = mode === "bass";
    this.element.classList.toggle("mode-bass", isBass);
    this.volBtn.classList.toggle("active", !isBass);
    this.volBtn.setAttribute("aria-selected", String(!isBass));
    this.bassBtn.classList.toggle("active", isBass);
    this.bassBtn.setAttribute("aria-selected", String(isBass));
    this.modeLabel.textContent = isBass ? "BASS" : "VOL";
    this.ring.setAttribute(
      "aria-label",
      isBass ? "Bass rotary dial" : "Volume rotary dial"
    );
    this.options.onModeChange(mode);
  }

  private nudge(direction: "up" | "down"): void {
    this.angleDeg += direction === "up" ? STEP_ANGLE_DEG : -STEP_ANGLE_DEG;
    this.applyRotation();
    this.flashReadout(direction === "up" ? "STEP +" : "STEP −");
    this.options.onStep(this.mode, direction);
  }

  private applyRotation(): void {
    this.rotor.style.transform = `rotate(${this.angleDeg}deg)`;
  }

  private flashReadout(text: string): void {
    this.readout.textContent = text;
    window.clearTimeout((this as unknown as { _t?: number })._t);
    (this as unknown as { _t?: number })._t = window.setTimeout(() => {
      this.readout.textContent = "Drag or scroll";
    }, 650);
  }

  private pointerAngle(e: PointerEvent): number {
    const rect = this.ring.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    return (Math.atan2(e.clientY - cy, e.clientX - cx) * 180) / Math.PI;
  }

  private dispatchDelta(deltaDeg: number): void {
    this.angleDeg += deltaDeg;
    this.pendingAngle += deltaDeg;
    this.applyRotation();

    const now = performance.now();
    if (now - this.lastDispatchAt < MIN_DISPATCH_INTERVAL_MS) {
      return;
    }

    if (Math.abs(this.pendingAngle) >= STEP_ANGLE_DEG) {
      const dir = this.pendingAngle > 0 ? "up" : "down";
      this.pendingAngle =
        this.pendingAngle > 0
          ? this.pendingAngle - STEP_ANGLE_DEG
          : this.pendingAngle + STEP_ANGLE_DEG;
      this.lastDispatchAt = now;
      this.flashReadout(dir === "up" ? "STEP +" : "STEP −");
      this.options.onStep(this.mode, dir);
    }
  }

  private bindPointerEvents(): void {
    this.ring.addEventListener("pointerdown", (e) => {
      this.ring.setPointerCapture(e.pointerId);
      this.ring.classList.add("dragging");
      this.lastPointerAngle = this.pointerAngle(e);
    });

    this.ring.addEventListener("pointermove", (e) => {
      if (this.lastPointerAngle === null) return;
      const next = this.pointerAngle(e);
      let delta = next - this.lastPointerAngle;
      if (delta > 180) delta -= 360;
      if (delta < -180) delta += 360;
      this.lastPointerAngle = next;
      this.dispatchDelta(delta);
    });

    const endDrag = () => {
      this.lastPointerAngle = null;
      this.pendingAngle = 0;
      this.ring.classList.remove("dragging");
    };
    this.ring.addEventListener("pointerup", endDrag);
    this.ring.addEventListener("pointercancel", endDrag);
  }

  private bindKeyboardAndWheel(): void {
    this.ring.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const now = performance.now();
        if (now - this.lastDispatchAt < MIN_DISPATCH_INTERVAL_MS) return;
        this.lastDispatchAt = now;
        this.nudge(e.deltaY < 0 ? "up" : "down");
      },
      { passive: false }
    );

    this.ring.addEventListener("keydown", (e) => {
      if (e.key === "ArrowUp" || e.key === "ArrowRight") {
        e.preventDefault();
        this.nudge("up");
      } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
        e.preventDefault();
        this.nudge("down");
      }
    });
  }
}
