import "./iconsheet.css";
import type { ComponentChildren } from "preact";
import { Overlay } from "../ui/Overlay";
import { EffortIcon, LineIcon, SizeIcon } from "./glyphs";

type Entry = { name: string; text: string; icon: ComponentChildren };
type Group = { title: string; note?: string; items: Entry[] };

const glyph = (cls: string, icon: ComponentChildren) => (
  <span class={`px-glyph ${cls}`} aria-hidden="true">
    {icon}
  </span>
);
const pip = (gate: string) => (
  <span class={`px-pip px-pip--${gate}`} data-i="D" aria-hidden="true" />
);
const who = (cls: string, dot?: string) => (
  <span class={`px-who ${cls}`} aria-hidden="true">
    <span class="px-who__av">{dot && <span class={`px-who__dot px-who__dot--${dot}`} />}</span>
  </span>
);

const GROUPS: Group[] = [
  {
    title: "Type",
    items: [
      {
        name: "Spec",
        text: "A page: work with documents",
        icon: glyph("px-glyph--type", <LineIcon name="spec" />),
      },
      {
        name: "Task",
        text: "A ticked box: one small job",
        icon: glyph("px-glyph--type", <LineIcon name="task" />),
      },
      {
        name: "Spike",
        text: "A flask: research, then a report",
        icon: glyph("px-glyph--type", <LineIcon name="spike" />),
      },
    ],
  },
  {
    title: "Category",
    items: [
      {
        name: "Feature",
        text: "A plus: something new",
        icon: glyph("px-glyph--category", <LineIcon name="feature" />),
      },
      {
        name: "Bug",
        text: "A beetle: something is broken",
        icon: glyph("px-glyph--category", <LineIcon name="bug" />),
      },
      {
        name: "NFR",
        text: "A gauge: speed, safety, quality",
        icon: glyph("px-glyph--category", <LineIcon name="nfr" />),
      },
      {
        name: "Chore",
        text: "A wrench: upkeep",
        icon: glyph("px-glyph--category", <LineIcon name="chore" />),
      },
    ],
  },
  {
    title: "Priority",
    note: "Medium is not shown on cards",
    items: [
      {
        name: "Low",
        text: "One arrow down",
        icon: glyph("px-glyph--low", <LineIcon name="low" />),
      },
      {
        name: "Medium",
        text: "Two level lines",
        icon: glyph("px-glyph--medium", <LineIcon name="medium" />),
      },
      {
        name: "High",
        text: "One arrow up",
        icon: glyph("px-glyph--high", <LineIcon name="high" />),
      },
      {
        name: "Urgent",
        text: "Two arrows up on a solid red tile",
        icon: glyph("px-glyph--urgent", <LineIcon name="urgent" />),
      },
    ],
  },
  {
    title: "Size",
    note: "Tiny is not shown on Tasks",
    items: [
      {
        name: "Tiny",
        text: "1 of 4 filled",
        icon: glyph("px-glyph--size", <SizeIcon size="tiny" />),
      },
      {
        name: "Small",
        text: "2 of 4 filled",
        icon: glyph("px-glyph--size", <SizeIcon size="small" />),
      },
      {
        name: "Medium",
        text: "3 of 4 filled",
        icon: glyph("px-glyph--size", <SizeIcon size="medium" />),
      },
      {
        name: "Large",
        text: "4 of 4 filled",
        icon: glyph("px-glyph--size", <SizeIcon size="large" />),
      },
    ],
  },
  {
    title: "Effort",
    items: [
      {
        name: "low",
        text: "1 of 5 bars",
        icon: glyph("px-glyph--effort", <EffortIcon level="low" />),
      },
      {
        name: "medium",
        text: "2 of 5 bars",
        icon: glyph("px-glyph--effort", <EffortIcon level="medium" />),
      },
      {
        name: "high",
        text: "3 of 5 bars",
        icon: glyph("px-glyph--effort", <EffortIcon level="high" />),
      },
      {
        name: "xhigh",
        text: "4 of 5 bars",
        icon: glyph("px-glyph--effort", <EffortIcon level="xhigh" />),
      },
      {
        name: "max",
        text: "5 of 5 bars",
        icon: glyph("px-glyph--effort", <EffortIcon level="max" />),
      },
    ],
  },
  {
    title: "Docs",
    note: "R Requirements, D Design, C Test cases, T Tasks",
    items: [
      { name: "Missing", text: "Dashed, nothing written yet", icon: pip("missing") },
      { name: "Draft", text: "Grey, solid edge", icon: pip("draft") },
      {
        name: "Waiting for approval",
        text: "Yellow with a dot on the corner",
        icon: pip("pending-review"),
      },
      { name: "Approved", text: "Filled green", icon: pip("approved") },
      {
        name: "Changes requested",
        text: "Red with a thick lower edge",
        icon: pip("changes-requested"),
      },
    ],
  },
  {
    title: "Agent",
    items: [
      { name: "Planned", text: "Dashed frame: not started yet", icon: who("px-who--planned") },
      { name: "Working", text: "Filled green dot", icon: who("", "working") },
      { name: "Idle", text: "Hollow dot", icon: who("", "idle") },
      { name: "Blocked or gone", text: "Red dot", icon: who("", "blocked") },
    ],
  },
];

export function IconSheet({ onClose }: { onClose: () => void }) {
  return (
    <Overlay size="lg" title="What the icons mean" onClose={onClose}>
      <div class="px-iconsheet">
        {GROUPS.map((g) => (
          <section class="px-iconsheet__group" key={g.title}>
            <h3 class="px-iconsheet__head">{g.title}</h3>
            {g.note && <p class="px-iconsheet__note">{g.note}</p>}
            <ul class="px-iconsheet__list">
              {g.items.map((e) => (
                <li class="px-iconsheet__row" key={e.name}>
                  <span class="px-iconsheet__icon">{e.icon}</span>
                  <span class="px-iconsheet__text">
                    <span class="px-iconsheet__name">{e.name}</span>
                    <span class="px-iconsheet__meaning">{e.text}</span>
                  </span>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </Overlay>
  );
}
