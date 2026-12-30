import { icons } from "../icons";
import type { DialMode } from "../types";

export interface DialOptions {
  onStep: (mode: DialMode, direction: "up" | "down") => void;
  onModeChange: (mode: DialMode) => void;
}

const SVG_NS = "http://www.w3.org/2000/svg";
const DIAL_CX = 120;
const DIAL_CY = 120;
const DEG_PER_STEP = 18;
const WHEEL_THROTTLE_MS = 95;
const HOLD_DELAY_MS = 300;
const HOLD_INTERVAL_MS = 120;
const PULSE_DURATION_MS = 420;
const BURST_RESET_MS = 850;

function polarToCartesian(
  cx: number,
  cy: number,
  r: number,
  angleDeg: number
): { x: number; y: number } {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

function describeArc(
  cx: number,
  cy: number,
  r: number,
  startAngle: number,
  endAngle: number
): string {
  const start = polarToCartesian(cx, cy, r, startAngle);
  const end = polarToCartesian(cx, cy, r, endAngle);
  const sweep = endAngle - startAngle;
  const largeArc = Math.abs(sweep) <= 180 ? "0" : "1";
  const sweepFlag = sweep >= 0 ? "1" : "0";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} ${sweepFlag} ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}

function vibrateLight(): void {
  try {
    navigator.vibrate?.(10);
  } catch {
    // Ignore unsupported vibration APIs
  }
}

export class TactileDial {
  readonly element: HTMLElement;
  private mode: DialMode = "volume";
  private rotorAngle = 0;
  private burstCount = 0;
  private burstTimer: number | undefined;
  private pulseUpTimer: number | undefined;
  private pulseDownTimer: number | undefined;
  private lastWheelAt = 0;

  private dragging = false;
  private lastPointerAngle: number | null = null;
  private accumAngle = 0;

  private readonly volBtn: HTMLButtonElement;
  private readonly bassBtn: HTMLButtonElement;
  private readonly surface: HTMLElement;
  private readonly pulseUpArc: SVGPathElement;
  private readonly pulseDownArc: SVGPathElement;
  private readonly rotorGroup: SVGGElement;
  private readonly restingLabelNothing: HTMLElement;
  private readonly restingLabelLogi: HTMLElement;
  private readonly restingCue: HTMLElement;
  private readonly burstEl: HTMLElement;
  private readonly options: DialOptions;

  constructor(options: DialOptions) {
    this.options = options;

    this.element = document.createElement("section");
    this.element.className = "dial-section";
    this.element.setAttribute("aria-label", "Volume and bass controller");

    // Top segmented mode selector: VOLUME | BASS
    const modeSwitch = document.createElement("div");
    modeSwitch.className = "mode-pill";
    modeSwitch.setAttribute("role", "tablist");
    modeSwitch.setAttribute("aria-label", "Control mode");

    this.volBtn = document.createElement("button");
    this.volBtn.type = "button";
    this.volBtn.className = "mode-pill-btn active";
    this.volBtn.textContent = "Volume";
    this.volBtn.setAttribute("role", "tab");
    this.volBtn.setAttribute("aria-selected", "true");
    this.volBtn.addEventListener("click", () => this.setMode("volume"));

    this.bassBtn = document.createElement("button");
    this.bassBtn.type = "button";
    this.bassBtn.className = "mode-pill-btn";
    this.bassBtn.textContent = "Bass";
    this.bassBtn.setAttribute("role", "tab");
    this.bassBtn.setAttribute("aria-selected", "false");
    this.bassBtn.addEventListener("click", () => this.setMode("bass"));

    modeSwitch.append(this.volBtn, this.bassBtn);

    // Dial stage: hold-to-step - | compact tactile rotary dial | hold-to-step +
    const stage = document.createElement("div");
    stage.className = "dial-stage";

    const downBtn = this.createStepButton("down", "Decrease", icons.minus(20));
    const upBtn = this.createStepButton("up", "Increase", icons.plus(20));

    this.surface = document.createElement("div");
    this.surface.className = "dial-surface";
    this.surface.tabIndex = 0;
    this.surface.setAttribute("role", "group");
    this.surface.setAttribute(
      "aria-label",
      "Volume rotary dial. Rotate, scroll, or use arrow keys to adjust."
    );

    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 240 240");
    svg.setAttribute("class", "dial-svg");
    svg.setAttribute("aria-hidden", "true");

    // Defs: subtle dot-grid pattern for Nothing dial face
    const defs = document.createElementNS(SVG_NS, "defs");
    const dotPattern = document.createElementNS(SVG_NS, "pattern");
    dotPattern.setAttribute("id", "z407-nothing-dot-grid");
    dotPattern.setAttribute("width", "10");
    dotPattern.setAttribute("height", "10");
    dotPattern.setAttribute("patternUnits", "userSpaceOnUse");
    const patternDot = document.createElementNS(SVG_NS, "circle");
    patternDot.setAttribute("cx", "5");
    patternDot.setAttribute("cy", "5");
    patternDot.setAttribute("r", "0.9");
    patternDot.setAttribute("fill", "#2A2A2E");
    dotPattern.append(patternDot);
    defs.append(dotPattern);

    // --- Face A: Nothing OS (flat #121214 disc + dot-grid + 24 circular dot-matrix ticks) ---
    const nothingFace = document.createElementNS(SVG_NS, "g");
    nothingFace.setAttribute("class", "dial-face-nothing");

    const nothingOuterRing = document.createElementNS(SVG_NS, "circle");
    nothingOuterRing.setAttribute("cx", String(DIAL_CX));
    nothingOuterRing.setAttribute("cy", String(DIAL_CY));
    nothingOuterRing.setAttribute("r", "106");
    nothingOuterRing.setAttribute("class", "nothing-ring-guide");

    const nothingDots = document.createElementNS(SVG_NS, "g");
    const nothingTickCount = 24;
    const nothingStart = -150;
    const nothingSweep = 300;
    for (let i = 0; i < nothingTickCount; i++) {
      const ratio = i / (nothingTickCount - 1);
      const angle = nothingStart + ratio * nothingSweep;
      const p = polarToCartesian(DIAL_CX, DIAL_CY, 108, angle);
      const dot = document.createElementNS(SVG_NS, "circle");
      dot.setAttribute("cx", p.x.toFixed(2));
      dot.setAttribute("cy", p.y.toFixed(2));
      const isAnchor = i === 0 || i === nothingTickCount - 1 || i === 11 || i === 12;
      dot.setAttribute("r", isAnchor ? "2.4" : "1.7");
      dot.setAttribute("class", isAnchor ? "nothing-dot-tick is-anchor" : "nothing-dot-tick");
      nothingDots.append(dot);
    }

    const nothingDisc = document.createElementNS(SVG_NS, "circle");
    nothingDisc.setAttribute("cx", String(DIAL_CX));
    nothingDisc.setAttribute("cy", String(DIAL_CY));
    nothingDisc.setAttribute("r", "78");
    nothingDisc.setAttribute("class", "nothing-disc");

    const nothingGridOverlay = document.createElementNS(SVG_NS, "circle");
    nothingGridOverlay.setAttribute("cx", String(DIAL_CX));
    nothingGridOverlay.setAttribute("cy", String(DIAL_CY));
    nothingGridOverlay.setAttribute("r", "74");
    nothingGridOverlay.setAttribute("fill", "url(#z407-nothing-dot-grid)");

    nothingFace.append(nothingOuterRing, nothingDots, nothingDisc, nothingGridOverlay);

    // --- Face B: Logitech Z407 puck (matte graphite #16181D + machined inner ring + 36 knurled hash ticks) ---
    const logiFace = document.createElementNS(SVG_NS, "g");
    logiFace.setAttribute("class", "dial-face-logitech");

    const logiTicks = document.createElementNS(SVG_NS, "g");
    const logiTickCount = 36;
    for (let i = 0; i < logiTickCount; i++) {
      const angle = (i / logiTickCount) * 360;
      const isMajor = i % 9 === 0;
      const p1 = polarToCartesian(DIAL_CX, DIAL_CY, isMajor ? 102 : 105, angle);
      const p2 = polarToCartesian(DIAL_CX, DIAL_CY, 113, angle);
      const tick = document.createElementNS(SVG_NS, "line");
      tick.setAttribute("x1", p1.x.toFixed(2));
      tick.setAttribute("y1", p1.y.toFixed(2));
      tick.setAttribute("x2", p2.x.toFixed(2));
      tick.setAttribute("y2", p2.y.toFixed(2));
      tick.setAttribute("class", isMajor ? "logi-hash-tick is-major" : "logi-hash-tick");
      logiTicks.append(tick);
    }

    const logiBaseTrack = document.createElementNS(SVG_NS, "circle");
    logiBaseTrack.setAttribute("cx", String(DIAL_CX));
    logiBaseTrack.setAttribute("cy", String(DIAL_CY));
    logiBaseTrack.setAttribute("r", "94");
    logiBaseTrack.setAttribute("class", "logi-base-track");

    const logiPuck = document.createElementNS(SVG_NS, "circle");
    logiPuck.setAttribute("cx", String(DIAL_CX));
    logiPuck.setAttribute("cy", String(DIAL_CY));
    logiPuck.setAttribute("r", "78");
    logiPuck.setAttribute("class", "logi-puck");

    const logiMachinedRing = document.createElementNS(SVG_NS, "circle");
    logiMachinedRing.setAttribute("cx", String(DIAL_CX));
    logiMachinedRing.setAttribute("cy", String(DIAL_CY));
    logiMachinedRing.setAttribute("r", "64");
    logiMachinedRing.setAttribute("class", "logi-machined-ring");

    logiFace.append(logiTicks, logiBaseTrack, logiPuck, logiMachinedRing);

    // Directional pulse arc paths (shared, styled per theme)
    this.pulseDownArc = document.createElementNS(SVG_NS, "path");
    this.pulseDownArc.setAttribute("d", describeArc(DIAL_CX, DIAL_CY, 94, -132, -8));
    this.pulseDownArc.setAttribute("class", "dial-pulse-arc dial-pulse-down");

    this.pulseUpArc = document.createElementNS(SVG_NS, "path");
    this.pulseUpArc.setAttribute("d", describeArc(DIAL_CX, DIAL_CY, 94, 8, 132));
    this.pulseUpArc.setAttribute("class", "dial-pulse-arc dial-pulse-up");

    // Endless rotary marker dot that tracks physical rotation steps
    this.rotorGroup = document.createElementNS(SVG_NS, "g");
    this.rotorGroup.setAttribute("class", "dial-rotor");
    const rotorDot = document.createElementNS(SVG_NS, "circle");
    rotorDot.setAttribute("cx", String(DIAL_CX));
    rotorDot.setAttribute("cy", "49");
    rotorDot.setAttribute("r", "3.2");
    rotorDot.setAttribute("class", "dial-rotor-dot");
    this.rotorGroup.append(rotorDot);

    svg.append(
      defs,
      nothingFace,
      logiFace,
      this.pulseDownArc,
      this.pulseUpArc,
      this.rotorGroup
    );

    // Honest Center Readout
    const readout = document.createElement("div");
    readout.className = "dial-readout";

    const restingWrap = document.createElement("div");
    restingWrap.className = "dial-resting";

    this.restingLabelNothing = document.createElement("span");
    this.restingLabelNothing.className = "dial-mode-label label-nothing";
    this.restingLabelLogi = document.createElement("span");
    this.restingLabelLogi.className = "dial-mode-label label-logi";

    this.restingCue = document.createElement("span");
    this.restingCue.className = "dial-cue";
    this.restingCue.textContent = "ROTATE OR STEP";

    restingWrap.append(
      this.restingLabelNothing,
      this.restingLabelLogi,
      this.restingCue
    );

    this.burstEl = document.createElement("span");
    this.burstEl.className = "dial-burst";
    this.burstEl.setAttribute("aria-live", "polite");

    readout.append(restingWrap, this.burstEl);
    this.surface.append(svg, readout);

    stage.append(downBtn, this.surface, upBtn);
    this.element.append(modeSwitch, stage);

    this.bindEvents();
    this.renderMode();
  }

  private createStepButton(
    dir: "up" | "down",
    label: string,
    iconSvg: SVGSVGElement
  ): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "step-btn";
    btn.setAttribute("aria-label", label);
    btn.append(iconSvg);

    let holdDelayTimer: number | undefined;
    let holdRepeatTimer: number | undefined;
    let activePointerId: number | null = null;

    const stopHold = () => {
      window.clearTimeout(holdDelayTimer);
      window.clearInterval(holdRepeatTimer);
      holdDelayTimer = undefined;
      holdRepeatTimer = undefined;
      activePointerId = null;
      btn.classList.remove("is-pressed");
    };

    btn.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 && e.pointerType === "mouse") return;
      e.preventDefault();
      stopHold();
      activePointerId = e.pointerId;
      btn.classList.add("is-pressed");
      vibrateLight();
      this.emitStep(dir);

      holdDelayTimer = window.setTimeout(() => {
        if (activePointerId === null) return;
        holdRepeatTimer = window.setInterval(() => {
          this.emitStep(dir);
        }, HOLD_INTERVAL_MS);
      }, HOLD_DELAY_MS);
    });

    btn.addEventListener("pointerup", stopHold);
    btn.addEventListener("pointercancel", stopHold);
    btn.addEventListener("pointerleave", stopHold);
    btn.addEventListener("contextmenu", (e) => e.preventDefault());

    // Keyboard activation (Enter / Space) without double-firing on pointer click
    btn.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (!e.repeat) {
          vibrateLight();
          this.emitStep(dir);
        }
      }
    });

    return btn;
  }

  getMode(): DialMode {
    return this.mode;
  }

  setMode(mode: DialMode): void {
    if (this.mode === mode) return;
    this.mode = mode;
    this.resetBurst();
    this.renderMode();
    this.options.onModeChange(mode);
  }

  triggerPulse(_mode: DialMode, dir: "up" | "down"): void {
    if (dir === "up") {
      this.pulseUpArc.classList.add("is-active");
      window.clearTimeout(this.pulseUpTimer);
      this.pulseUpTimer = window.setTimeout(() => {
        this.pulseUpArc.classList.remove("is-active");
      }, PULSE_DURATION_MS);
    } else {
      this.pulseDownArc.classList.add("is-active");
      window.clearTimeout(this.pulseDownTimer);
      this.pulseDownTimer = window.setTimeout(() => {
        this.pulseDownArc.classList.remove("is-active");
      }, PULSE_DURATION_MS);
    }
  }

  private emitStep(dir: "up" | "down"): void {
    this.rotorAngle += dir === "up" ? DEG_PER_STEP : -DEG_PER_STEP;
    this.rotorGroup.style.transform = `rotate(${this.rotorAngle}deg)`;

    this.burstCount += dir === "up" ? 1 : -1;
    const text =
      this.burstCount > 0 ? `+${this.burstCount}` : String(this.burstCount);
    this.burstEl.textContent = text;
    this.surface.classList.add("is-stepping");

    // Re-trigger micro pop animation cleanly
    this.burstEl.classList.remove("pop");
    void this.burstEl.offsetWidth;
    this.burstEl.classList.add("pop");

    this.triggerPulse(this.mode, dir);

    window.clearTimeout(this.burstTimer);
    this.burstTimer = window.setTimeout(() => {
      this.resetBurst();
    }, BURST_RESET_MS);

    this.options.onStep(this.mode, dir);
  }

  private resetBurst(): void {
    window.clearTimeout(this.burstTimer);
    this.burstTimer = undefined;
    this.burstCount = 0;
    this.surface.classList.remove("is-stepping");
    this.burstEl.classList.remove("pop");
  }

  private renderMode(): void {
    const isBass = this.mode === "bass";
    this.element.classList.toggle("mode-bass", isBass);
    this.volBtn.classList.toggle("active", !isBass);
    this.volBtn.setAttribute("aria-selected", String(!isBass));
    this.bassBtn.classList.toggle("active", isBass);
    this.bassBtn.setAttribute("aria-selected", String(isBass));

    this.restingLabelNothing.textContent = isBass ? "BASS" : "VOL";
    this.restingLabelLogi.textContent = isBass ? "BASS" : "VOLUME";

    this.surface.setAttribute(
      "aria-label",
      isBass
        ? "Bass rotary dial. Rotate, scroll, or use arrow keys to adjust."
        : "Volume rotary dial. Rotate, scroll, or use arrow keys to adjust."
    );
  }

  private angleFromPointer(e: PointerEvent): number {
    const rect = this.surface.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    return (Math.atan2(e.clientY - cy, e.clientX - cx) * 180) / Math.PI;
  }

  private bindEvents(): void {
    this.surface.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 && e.pointerType === "mouse") return;
      this.dragging = true;
      this.accumAngle = 0;
      this.lastPointerAngle = this.angleFromPointer(e);
      this.surface.classList.add("dragging");
      this.surface.setPointerCapture(e.pointerId);
    });

    this.surface.addEventListener("pointermove", (e) => {
      if (!this.dragging || this.lastPointerAngle === null) return;
      const nextAngle = this.angleFromPointer(e);
      let delta = nextAngle - this.lastPointerAngle;
      // Normalize wrap-around across -180..+180
      if (delta > 180) delta -= 360;
      if (delta < -180) delta += 360;

      this.lastPointerAngle = nextAngle;
      this.accumAngle += delta;

      while (this.accumAngle >= DEG_PER_STEP) {
        this.accumAngle -= DEG_PER_STEP;
        this.emitStep("up");
      }
      while (this.accumAngle <= -DEG_PER_STEP) {
        this.accumAngle += DEG_PER_STEP;
        this.emitStep("down");
      }
    });

    const endDrag = () => {
      this.dragging = false;
      this.lastPointerAngle = null;
      this.accumAngle = 0;
      this.surface.classList.remove("dragging");
    };
    this.surface.addEventListener("pointerup", endDrag);
    this.surface.addEventListener("pointercancel", endDrag);

    this.surface.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const now = performance.now();
        if (now - this.lastWheelAt < WHEEL_THROTTLE_MS) return;
        this.lastWheelAt = now;
        this.emitStep(e.deltaY < 0 ? "up" : "down");
      },
      { passive: false }
    );

    this.surface.addEventListener("keydown", (e) => {
      switch (e.key) {
        case "ArrowUp":
        case "ArrowRight":
          e.preventDefault();
          this.emitStep("up");
          break;
        case "ArrowDown":
        case "ArrowLeft":
          e.preventDefault();
          this.emitStep("down");
          break;
      }
    });
  }
}
