import { icons } from "../icons";
import type { DialMode } from "../types";

export interface DialOptions {
  onStep: (mode: DialMode, direction: "up" | "down") => void;
  onModeChange: (mode: DialMode) => void;
}

const SVG_NS = "http://www.w3.org/2000/svg";
const MIN_LEVEL = 0;
const MAX_LEVEL = 100;
const STEP_SIZE = 4; // 25 discrete BLE steps across 0..100
const MIN_STEP_INTERVAL_MS = 65;

const DIAL_CX = 120;
const DIAL_CY = 120;
const ARC_RADIUS = 94;
const START_DEG = -135;
const END_DEG = 135;
const SWEEP_DEG = END_DEG - START_DEG; // 270°
const TOTAL_TICKS = 25;

const STORAGE_KEYS: Record<DialMode, string> = {
  volume: "z407.level.volume",
  bass: "z407.level.bass",
};

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function loadLevel(mode: DialMode): number {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEYS[mode]);
    if (raw === null) return 50;
    const parsed = Number.parseInt(raw, 10);
    if (Number.isNaN(parsed)) return 50;
    return clamp(parsed, MIN_LEVEL, MAX_LEVEL);
  } catch {
    return 50;
  }
}

function saveLevel(mode: DialMode, value: number): void {
  try {
    window.localStorage.setItem(STORAGE_KEYS[mode], String(value));
  } catch {
    // Ignore storage quota or restricted environments
  }
}

function polarToCartesian(cx: number, cy: number, r: number, angleDeg: number): { x: number; y: number } {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

function describeArc(cx: number, cy: number, r: number, startAngle: number, endAngle: number): string {
  const start = polarToCartesian(cx, cy, r, startAngle);
  const end = polarToCartesian(cx, cy, r, endAngle);
  const largeArc = endAngle - startAngle <= 180 ? "0" : "1";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} 1 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}

export class BoundedDial {
  readonly element: HTMLElement;
  private mode: DialMode = "volume";
  private readonly levels: Record<DialMode, number>;
  private readonly sentStep: Record<DialMode, number>;
  private readonly pendingQueue: { mode: DialMode; dir: "up" | "down" }[] = [];
  private drainTimer: number | undefined;
  private lastWheelAt = 0;
  private dragging = false;

  private readonly volBtn: HTMLButtonElement;
  private readonly bassBtn: HTMLButtonElement;
  private readonly surface: HTMLElement;
  private readonly progressArc: SVGPathElement;
  private readonly thumbDot: SVGCircleElement;
  private readonly tickLines: SVGLineElement[] = [];
  private readonly arcLength: number;
  private readonly valueEl: HTMLElement;
  private readonly labelEl: HTMLElement;
  private readonly options: DialOptions;

  constructor(options: DialOptions) {
    this.options = options;

    this.levels = {
      volume: loadLevel("volume"),
      bass: loadLevel("bass"),
    };
    this.sentStep = {
      volume: Math.round(this.levels.volume / STEP_SIZE),
      bass: Math.round(this.levels.bass / STEP_SIZE),
    };

    this.element = document.createElement("section");
    this.element.className = "dial-section";
    this.element.setAttribute("aria-label", "Volume and bass controller");

    // Mode pill toggle: Volume | Bass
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

    // Dial stage: - button | bounded SVG arc dial | + button
    const stage = document.createElement("div");
    stage.className = "dial-stage";

    const downBtn = document.createElement("button");
    downBtn.type = "button";
    downBtn.className = "step-btn";
    downBtn.setAttribute("aria-label", "Decrease");
    downBtn.append(icons.minus(20));
    downBtn.addEventListener("click", () => this.nudge("down"));

    this.surface = document.createElement("div");
    this.surface.className = "dial-surface";
    this.surface.tabIndex = 0;
    this.surface.setAttribute("role", "slider");
    this.surface.setAttribute("aria-valuemin", String(MIN_LEVEL));
    this.surface.setAttribute("aria-valuemax", String(MAX_LEVEL));

    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 240 240");
    svg.setAttribute("class", "dial-svg");
    svg.setAttribute("aria-hidden", "true");

    // Radial tick marks (25 crisp marks across 270°)
    const ticksGroup = document.createElementNS(SVG_NS, "g");
    ticksGroup.setAttribute("class", "dial-ticks");
    for (let i = 0; i < TOTAL_TICKS; i++) {
      const ratio = i / (TOTAL_TICKS - 1);
      const angle = START_DEG + ratio * SWEEP_DEG;
      const isMajor = i === 0 || i === 12 || i === TOTAL_TICKS - 1;
      const innerR = isMajor ? 105 : 107;
      const outerR = isMajor ? 116 : 114;
      const p1 = polarToCartesian(DIAL_CX, DIAL_CY, innerR, angle);
      const p2 = polarToCartesian(DIAL_CX, DIAL_CY, outerR, angle);
      const line = document.createElementNS(SVG_NS, "line");
      line.setAttribute("x1", p1.x.toFixed(2));
      line.setAttribute("y1", p1.y.toFixed(2));
      line.setAttribute("x2", p2.x.toFixed(2));
      line.setAttribute("y2", p2.y.toFixed(2));
      line.setAttribute("class", isMajor ? "dial-tick is-major" : "dial-tick");
      ticksGroup.append(line);
      this.tickLines.push(line);
    }

    // Arc track
    const fullArcPath = describeArc(DIAL_CX, DIAL_CY, ARC_RADIUS, START_DEG, END_DEG);
    const trackArc = document.createElementNS(SVG_NS, "path");
    trackArc.setAttribute("d", fullArcPath);
    trackArc.setAttribute("class", "dial-track");

    // Active progress arc
    this.progressArc = document.createElementNS(SVG_NS, "path");
    this.progressArc.setAttribute("d", fullArcPath);
    this.progressArc.setAttribute("class", "dial-progress");
    this.arcLength = (2 * Math.PI * ARC_RADIUS * SWEEP_DEG) / 360;
    this.progressArc.style.strokeDasharray = `${this.arcLength} ${this.arcLength}`;

    // Tactile center puck inside SVG (flat matte circle)
    const puck = document.createElementNS(SVG_NS, "circle");
    puck.setAttribute("cx", String(DIAL_CX));
    puck.setAttribute("cy", String(DIAL_CY));
    puck.setAttribute("r", "70");
    puck.setAttribute("class", "dial-puck");

    // Thumb indicator dot riding along the active arc
    this.thumbDot = document.createElementNS(SVG_NS, "circle");
    this.thumbDot.setAttribute("r", "7");
    this.thumbDot.setAttribute("class", "dial-thumb");

    svg.append(ticksGroup, trackArc, this.progressArc, puck, this.thumbDot);

    // Center numeric readout overlay
    const readout = document.createElement("div");
    readout.className = "dial-readout";

    this.valueEl = document.createElement("span");
    this.valueEl.className = "dial-value";

    this.labelEl = document.createElement("span");
    this.labelEl.className = "dial-mode-label";

    readout.append(this.valueEl, this.labelEl);
    this.surface.append(svg, readout);

    const upBtn = document.createElement("button");
    upBtn.type = "button";
    upBtn.className = "step-btn";
    upBtn.setAttribute("aria-label", "Increase");
    upBtn.append(icons.plus(20));
    upBtn.addEventListener("click", () => this.nudge("up"));

    stage.append(downBtn, this.surface, upBtn);
    this.element.append(modeSwitch, stage);

    this.bindEvents();
    this.render();
  }

  getMode(): DialMode {
    return this.mode;
  }

  getLevel(mode: DialMode = this.mode): number {
    return this.levels[mode];
  }

  setMode(mode: DialMode): void {
    this.mode = mode;
    const isBass = mode === "bass";
    this.element.classList.toggle("mode-bass", isBass);
    this.volBtn.classList.toggle("active", !isBass);
    this.volBtn.setAttribute("aria-selected", String(!isBass));
    this.bassBtn.classList.toggle("active", isBass);
    this.bassBtn.setAttribute("aria-selected", String(isBass));
    this.render();
    this.options.onModeChange(mode);
  }

  private setLevelFromUser(nextLevel: number): void {
    const mode = this.mode;
    const clamped = clamp(Math.round(nextLevel), MIN_LEVEL, MAX_LEVEL);
    if (clamped === this.levels[mode]) return;

    this.levels[mode] = clamped;
    saveLevel(mode, clamped);
    this.render();

    const targetStep = Math.round(clamped / STEP_SIZE);
    this.enqueueToTarget(mode, targetStep);
  }

  private nudge(direction: "up" | "down"): void {
    const mode = this.mode;
    const delta = direction === "up" ? STEP_SIZE : -STEP_SIZE;
    const next = clamp(this.levels[mode] + delta, MIN_LEVEL, MAX_LEVEL);
    this.levels[mode] = next;
    this.sentStep[mode] = Math.round(next / STEP_SIZE);
    saveLevel(mode, next);
    this.render();

    // Always emit 1 relative step so users can re-sync at 0 or 100
    this.enqueueStep(mode, direction);
  }

  private enqueueToTarget(mode: DialMode, targetStep: number): void {
    // Drop existing queued steps for this mode and compute fresh net delta
    const currentEffective = this.sentStep[mode] + this.queuedDelta(mode);
    const diff = targetStep - currentEffective;
    if (diff === 0) return;

    // Replace queued steps for this mode with the shortest path from sentStep to targetStep
    for (let i = this.pendingQueue.length - 1; i >= 0; i--) {
      if (this.pendingQueue[i].mode === mode) {
        this.pendingQueue.splice(i, 1);
      }
    }
    const netDiff = targetStep - this.sentStep[mode];
    const dir: "up" | "down" = netDiff > 0 ? "up" : "down";
    const count = Math.abs(netDiff);
    for (let i = 0; i < count; i++) {
      this.pendingQueue.push({ mode, dir });
    }
    this.startDrain();
  }

  private queuedDelta(mode: DialMode): number {
    let delta = 0;
    for (const item of this.pendingQueue) {
      if (item.mode === mode) {
        delta += item.dir === "up" ? 1 : -1;
      }
    }
    return delta;
  }

  private enqueueStep(mode: DialMode, dir: "up" | "down"): void {
    this.pendingQueue.push({ mode, dir });
    this.startDrain();
  }

  private startDrain(): void {
    if (this.drainTimer !== undefined) return;
    const stepNext = () => {
      const next = this.pendingQueue.shift();
      if (!next) {
        this.drainTimer = undefined;
        return;
      }
      this.sentStep[next.mode] = clamp(
        this.sentStep[next.mode] + (next.dir === "up" ? 1 : -1),
        0,
        Math.round(MAX_LEVEL / STEP_SIZE)
      );
      this.options.onStep(next.mode, next.dir);
      if (this.pendingQueue.length > 0) {
        this.drainTimer = window.setTimeout(stepNext, MIN_STEP_INTERVAL_MS);
      } else {
        this.drainTimer = undefined;
      }
    };
    stepNext();
  }

  private levelFromPointer(e: PointerEvent): number {
    const rect = this.surface.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;

    // 0° is straight up, -180..+180
    let deg = (Math.atan2(dx, -dy) * 180) / Math.PI;
    const current = this.levels[this.mode];

    // Guard bottom gap so dragging past max/min never wraps across 100 <-> 0
    if (deg < START_DEG && current > 75) {
      deg = END_DEG;
    } else if (deg > END_DEG && current < 25) {
      deg = START_DEG;
    } else {
      deg = clamp(deg, START_DEG, END_DEG);
    }

    const ratio = (deg - START_DEG) / SWEEP_DEG;
    return ratio * (MAX_LEVEL - MIN_LEVEL) + MIN_LEVEL;
  }

  private render(): void {
    const mode = this.mode;
    const level = this.levels[mode];
    const ratio = (level - MIN_LEVEL) / (MAX_LEVEL - MIN_LEVEL);
    const angle = START_DEG + ratio * SWEEP_DEG;

    const dashOffset = this.arcLength * (1 - ratio);
    this.progressArc.style.strokeDashoffset = String(dashOffset);

    const thumb = polarToCartesian(DIAL_CX, DIAL_CY, ARC_RADIUS, angle);
    this.thumbDot.setAttribute("cx", thumb.x.toFixed(2));
    this.thumbDot.setAttribute("cy", thumb.y.toFixed(2));

    const activeTickCount = Math.round(ratio * (TOTAL_TICKS - 1));
    this.tickLines.forEach((line, idx) => {
      line.classList.toggle("is-active", ratio > 0 && idx <= activeTickCount);
    });

    this.valueEl.textContent = String(level);
    this.labelEl.textContent = mode === "bass" ? "BASS" : "VOLUME";

    this.surface.setAttribute(
      "aria-label",
      mode === "bass" ? "Bass level" : "Volume level"
    );
    this.surface.setAttribute("aria-valuenow", String(level));
    this.surface.setAttribute("aria-valuetext", `${level}%`);
  }

  private bindEvents(): void {
    this.surface.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 && e.pointerType === "mouse") return;
      this.dragging = true;
      this.surface.classList.add("dragging");
      this.surface.setPointerCapture(e.pointerId);
      this.setLevelFromUser(this.levelFromPointer(e));
    });

    this.surface.addEventListener("pointermove", (e) => {
      if (!this.dragging) return;
      this.setLevelFromUser(this.levelFromPointer(e));
    });

    const endDrag = () => {
      this.dragging = false;
      this.surface.classList.remove("dragging");
    };
    this.surface.addEventListener("pointerup", endDrag);
    this.surface.addEventListener("pointercancel", endDrag);

    this.surface.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const now = performance.now();
        if (now - this.lastWheelAt < MIN_STEP_INTERVAL_MS) return;
        this.lastWheelAt = now;
        this.nudge(e.deltaY < 0 ? "up" : "down");
      },
      { passive: false }
    );

    this.surface.addEventListener("keydown", (e) => {
      const current = this.levels[this.mode];
      switch (e.key) {
        case "ArrowUp":
        case "ArrowRight":
          e.preventDefault();
          this.nudge("up");
          break;
        case "ArrowDown":
        case "ArrowLeft":
          e.preventDefault();
          this.nudge("down");
          break;
        case "PageUp":
          e.preventDefault();
          this.setLevelFromUser(current + STEP_SIZE * 3);
          break;
        case "PageDown":
          e.preventDefault();
          this.setLevelFromUser(current - STEP_SIZE * 3);
          break;
        case "Home":
          e.preventDefault();
          this.setLevelFromUser(MIN_LEVEL);
          break;
        case "End":
          e.preventDefault();
          this.setLevelFromUser(MAX_LEVEL);
          break;
      }
    });
  }
}
