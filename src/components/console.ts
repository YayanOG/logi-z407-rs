import type { DiagnosticFrame } from "../types";

export interface ConsoleOptions {
  onSendRaw: (hex: string) => void;
  onClear: () => void;
}

function formatTime(ms: number): string {
  const d = new Date(ms);
  return d.toTimeString().slice(0, 8);
}

export class DiagnosticConsole {
  readonly element: HTMLElement;
  private readonly list: HTMLElement;
  private readonly rawInput: HTMLInputElement;
  private frames: DiagnosticFrame[] = [];
  private filter: "all" | "tx" | "rx" | "system" = "all";

  constructor(options: ConsoleOptions) {
    this.element = document.createElement("section");
    this.element.className = "drawer-section console-panel";
    this.element.setAttribute("aria-label", "Diagnostic hex console");

    const header = document.createElement("div");
    header.className = "console-header";

    const title = document.createElement("h2");
    title.className = "drawer-label";
    title.textContent = "TX / RX Console";

    const actions = document.createElement("div");
    actions.className = "console-actions";

    const filterSelect = document.createElement("select");
    filterSelect.className = "console-select";
    filterSelect.setAttribute("aria-label", "Filter log frames");
    for (const [val, label] of [
      ["all", "All"],
      ["tx", "TX"],
      ["rx", "RX"],
      ["system", "SYS"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = val;
      opt.textContent = label;
      filterSelect.append(opt);
    }
    filterSelect.addEventListener("change", () => {
      this.filter = filterSelect.value as typeof this.filter;
      this.render();
    });

    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "mini-btn";
    copyBtn.textContent = "Copy";
    copyBtn.addEventListener("click", async () => {
      const text = this.frames
        .map(
          (f) =>
            `${formatTime(f.timestamp_ms)} [${f.direction.toUpperCase()}] ${
              f.hex ? f.hex + " " : ""
            }${f.description}`
        )
        .join("\n");
      try {
        await navigator.clipboard.writeText(text);
        copyBtn.textContent = "Copied";
        window.setTimeout(() => {
          copyBtn.textContent = "Copy";
        }, 1200);
      } catch {
        copyBtn.textContent = "Failed";
        window.setTimeout(() => {
          copyBtn.textContent = "Copy";
        }, 1200);
      }
    });

    const clearBtn = document.createElement("button");
    clearBtn.type = "button";
    clearBtn.className = "mini-btn";
    clearBtn.textContent = "Clear";
    clearBtn.addEventListener("click", () => {
      this.frames = [];
      this.render();
      options.onClear();
    });

    actions.append(filterSelect, copyBtn, clearBtn);
    header.append(title, actions);

    this.list = document.createElement("div");
    this.list.className = "console-log";
    this.list.setAttribute("role", "log");
    this.list.setAttribute("aria-live", "polite");

    const form = document.createElement("form");
    form.className = "raw-form";
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      const val = this.rawInput.value.trim();
      if (!val) return;
      options.onSendRaw(val);
      this.rawInput.value = "";
    });

    this.rawInput = document.createElement("input");
    this.rawInput.type = "text";
    this.rawInput.className = "raw-input";
    this.rawInput.placeholder = "Hex (e.g. 84 05, 80 02)";
    this.rawInput.setAttribute("aria-label", "Raw hex command");
    this.rawInput.autocomplete = "off";
    this.rawInput.spellcheck = false;

    const sendBtn = document.createElement("button");
    sendBtn.type = "submit";
    sendBtn.className = "btn";
    sendBtn.textContent = "Send";

    form.append(this.rawInput, sendBtn);
    this.element.append(header, this.list, form);
    this.render();
  }

  setFrames(frames: DiagnosticFrame[]): void {
    this.frames = frames.slice(-500);
    this.render();
  }

  pushFrame(frame: DiagnosticFrame): void {
    this.frames.push(frame);
    if (this.frames.length > 500) {
      this.frames.shift();
    }
    this.render();
  }

  private render(): void {
    const visible =
      this.filter === "all"
        ? this.frames
        : this.frames.filter((f) => f.direction === this.filter);

    if (visible.length === 0) {
      const empty = document.createElement("div");
      empty.className = "console-empty";
      empty.textContent = "No frames yet. Connect to inspect BLE traffic.";
      this.list.replaceChildren(empty);
      return;
    }

    const frag = document.createDocumentFragment();
    for (const f of visible) {
      const row = document.createElement("div");
      row.className = `log-row dir-${f.direction}`;

      const time = document.createElement("span");
      time.className = "log-time";
      time.textContent = formatTime(f.timestamp_ms);

      const badge = document.createElement("span");
      badge.className = `log-badge badge-${f.direction}`;
      badge.textContent = f.direction.toUpperCase();

      const body = document.createElement("span");
      body.className = "log-body";
      if (f.hex) {
        const hexSpan = document.createElement("code");
        hexSpan.className = "log-hex";
        hexSpan.textContent = f.hex;
        body.append(hexSpan, " ");
      }
      body.append(f.description);

      row.append(time, badge, body);
      frag.append(row);
    }

    this.list.replaceChildren(frag);
    this.list.scrollTop = this.list.scrollHeight;
  }
}
