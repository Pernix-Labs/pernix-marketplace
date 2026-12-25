/** @jsxImportSource preact */
// Design-only: mounts the Pause UX into the running web app with the app's own UI components, for screenshots.
import { render } from "preact";
import { useState } from "preact/hooks";
import { Banner } from "../../../../web/src/ui/Banner";
import { Button } from "../../../../web/src/ui/Button";
import { Overlay } from "../../../../web/src/ui/Overlay";
import { Select } from "../../../../web/src/ui/Select";
import { TextField } from "../../../../web/src/ui/TextField";
import { Toast } from "../../../../web/src/ui/Toast";
import { useMobile } from "../../../../web/src/ui/media";
import "./pause.css";

// The two icons the build adds to web/src/ui/icons.ts, drawn like the design system's (16 grid, 1.5 stroke).
const PATH = { pause: "M5.5 3.5 L5.5 12.5 M10.5 3.5 L10.5 12.5", play: "M5 3.5 L12 8 L5 12.5 Z" };

// Busy indicator for icon buttons (F11): a faint ring with a quarter arc, same grid and stroke. Its shape differs
// from play, so it does not rely on colour; it turns only without prefers-reduced-motion (pause.css).
function PxBusy() {
  return (
    <svg class="px-icon px-busy" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <circle cx="8" cy="8" r="5.25" fill="none" stroke="currentColor" stroke-width="1.5" opacity="0.3" />
      <path class="px-busy__arc" d="M8 2.75 A5.25 5.25 0 0 1 13.25 8" fill="none" stroke="currentColor"
        stroke-width="1.5" stroke-linecap="round" />
    </svg>
  );
}

function PxIcon({ name }: { name: keyof typeof PATH }) {
  return (
    <svg class="px-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <path d={PATH[name]} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"
        stroke-linejoin="round" />
    </svg>
  );
}

// busy: aria-disabled, not native disabled, so the button stays focusable and its name and tooltip say why.
function IconBtn({ icon, label, variant, size, onClick, busy }: {
  icon: keyof typeof PATH; label: string; variant: "ghost" | "secondary"; size: "md" | "sm" | "touch";
  onClick?: () => void; busy?: boolean;
}) {
  return (
    <button type="button" aria-label={label} title={label} onClick={busy ? undefined : onClick}
      aria-disabled={busy || undefined} aria-busy={busy || undefined}
      class={`px-iconbtn px-iconbtn--${variant} px-iconbtn--${size}${busy ? " px-iconbtn--busy" : ""}`}>
      {busy ? <PxBusy /> : <PxIcon name={icon} />}
    </button>
  );
}

// stopping: agents of a paused project still in their turn (R9.1). status: the banner's second line (R9.3, R9.4).
type Project = { name: string; agents: number; paused?: string; stopping?: number };
type State = {
  projects: Project[]; reason?: string; chosen?: string[]; dialog?: "pause" | "resume"; status?: string;
};

const agents = (n: number) => `${n} agent${n === 1 ? " is" : "s are"} still stopping`;
// R9.5: Resume is busy while no paused project has fully stopped; its name says how many still stop.
function resumeBtn(s: State) {
  const p = s.projects.filter((x) => x.paused);
  const n = p.reduce((a, x) => a + (x.stopping ?? 0), 0);
  const busy = p.length > 0 && p.every((x) => (x.stopping ?? 0) > 0);
  return { icon: "play" as const, label: busy ? `Resume agents, ${agents(n)}` : "Resume agents", busy };
}

const Q = (s: string) => document.querySelector<HTMLElement>(s);
const host = (before: Element | null, parent: Element, cls = "") => {
  const h = document.createElement("span");
  h.style.display = "contents";
  h.className = cls;
  parent.insertBefore(h, before);
  return h;
};

function PauseDialog({ s }: { s: State }) {
  const mobile = useMobile();
  const size = mobile ? "touch" : "md";
  const open = s.projects.filter((p) => !p.paused);
  const [chosen, setChosen] = useState(s.chosen ?? open.filter((p) => p.agents > 0).map((p) => p.name));
  const [reason, setReason] = useState(s.reason ?? "");
  const n = chosen.length;
  const chip = (lab: string) => (
    <button type="button" class={`px-fb-chip px-fb-chip--toggle${reason === lab ? " px-fb-chip--applied" : ""}`}
      aria-pressed={reason === lab} onClick={() => setReason(lab)}>
      {lab}
    </button>
  );
  return (
    <Overlay size="md" title="Pause agents" onClose={() => {}}
      summary="Agents in the chosen projects get a message to pause. Their work and branches stay."
      footer={[
        <Button key="c" size={size}>Cancel</Button>,
        <Button key="p" variant="primary" size={size} disabled={!n}>
          {n ? `Pause ${n} project${n > 1 ? "s" : ""}` : "Pause agents"}
        </Button>,
      ]}>
      <Select multiple label="Projects" size={size} value={chosen} onChange={setChosen}
        placeholder="Choose projects"
        helper={n ? "Every agent working in these projects gets the message." : "Choose at least one project."}
        options={s.projects.map((p) => ({
          value: p.name,
          label: p.name,
          disabled: !!p.paused,
          helper: p.paused ? `Paused · ${p.paused}` : p.agents ? `${p.agents} agents working` : "No agents working",
        }))} />
      <TextField label="Reason (optional)" size={size} value={reason} placeholder="Why are you pausing?"
        helper="Shared with the agents in the pause message."
        onInput={(e) => setReason((e.currentTarget as HTMLInputElement).value)} />
      <div class="px-pause-chips" role="group" aria-label="Suggested reasons">
        {chip("Orca Restart")}
        {chip("Machine Restart")}
      </div>
    </Overlay>
  );
}

function ResumeDialog({ s }: { s: State }) {
  const mobile = useMobile();
  const size = mobile ? "touch" : "md";
  const paused = s.projects.filter((p) => p.paused);
  const [chosen, setChosen] = useState(paused.filter((p) => !p.stopping).map((p) => p.name));
  const n = chosen.length;
  return (
    <Overlay size="sm" title="Resume agents" onClose={() => {}}
      summary="Agents in the chosen projects get a message to carry on where they stopped."
      footer={[
        <Button key="c" size={size}>Cancel</Button>,
        <Button key="p" variant="primary" size={size} disabled={!n}>
          {`Resume ${n} project${n > 1 ? "s" : ""}`}
        </Button>,
      ]}>
      <Select multiple label="Projects" size={size} value={chosen} onChange={setChosen}
        helper="Paused projects you leave out stay paused."
        options={paused.map((p) => ({
          value: p.name,
          label: p.name,
          disabled: !!p.stopping,
          helper: p.stopping ? `Paused · ${p.paused} · ${agents(p.stopping)}` : `Paused · ${p.paused}`,
        }))} />
    </Overlay>
  );
}

function pausedText(s: State) {
  const p = s.projects.filter((x) => x.paused);
  const names = p.length === 1 ? p[0].name : `${p.slice(0, -1).map((x) => x.name).join(", ")} and ${p.at(-1)?.name}`;
  return { title: `Agents paused in ${names}`, body: `Reason: ${p[0]?.paused} · paused by you 12m ago` };
}

const api = {
  bar(s: State) {
    const all = s.projects.every((p) => p.paused);
    const props = all ? resumeBtn(s) : { icon: "pause" as const, label: "Pause agents" };
    const desk = Q(".px-topbar__end");
    if (desk) render(<IconBtn {...props} variant="secondary" size="md" />,
      host(desk.querySelector(".px-btn"), desk));
    const mob = Q(".px-mhead__end");
    if (mob) render(<IconBtn {...props} variant="ghost" size="touch" />,
      host(mob.querySelector(".px-iconbtn"), mob));
  },
  banner(s: State, anchor: string, extra = "") {
    const a = Q(anchor);
    if (!a?.parentElement) throw new Error(`no ${anchor}`);
    const mobile = matchMedia("(max-width: 639.98px)").matches;
    const t = pausedText(s);
    // The project banner replaces the item's own Paused notice, so the page never shows two.
    for (const b of document.querySelectorAll(".px-banner"))
      if (b.querySelector(".px-banner__title")?.textContent === "Paused") (b as HTMLElement).style.display = "none";
    const wrap = host(a, a.parentElement, "px-pause-banner");
    render(
      <Banner tone="warning" title={t.title} size={mobile ? "mobile" : "desktop"}>
        {t.body + extra}
        {s.status && <br />}
        {s.status}
      </Banner>,
      wrap,
    );
    // The Banner puts a mobile action under the text; an icon-only action goes at the right at every size.
    const b = wrap.querySelector(".px-banner");
    if (b) render(<IconBtn {...resumeBtn(s)} variant="secondary" size={mobile ? "touch" : "sm"} />,
      host(null, b));
  },
  dialog(s: State) {
    const el = document.createElement("div");
    document.body.appendChild(el);
    render(s.dialog === "resume" ? <ResumeDialog s={s} /> : <PauseDialog s={s} />, el);
  },
  toast(msg: string) {
    const el = document.createElement("div");
    el.className = "px-toasts";
    document.body.appendChild(el);
    render(<Toast tone="success">{msg}</Toast>, el);
  },
  tip(sel: string, text: string) {
    const b = Q(sel)?.getBoundingClientRect();
    if (!b) throw new Error(`no ${sel}`);
    const t = document.createElement("div");
    t.className = "px-tip px-tip--on";
    t.textContent = text;
    Object.assign(t.style, { left: `${b.left + b.width / 2}px`, top: `${b.bottom + 6}px`, animation: "none" });
    document.body.appendChild(t);
  },
};

(window as unknown as { pxPause: typeof api }).pxPause = api;
