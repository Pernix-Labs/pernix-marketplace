import { useRef, useState } from "preact/hooks";
import type { AssignedExpert, ItemExperts, ItemPart } from "../api";
import { call, refusal } from "../client/http";
import { newKey } from "../client/key";
import { docLabel, modelLabel } from "../text/labels";
import { ruleText } from "../text/rules";
import { logoFor } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { Overlay } from "../ui/Overlay";
import { Select } from "../ui/Select";
import { Toggle } from "../ui/Toggle";

const SUMMARY = "Agents on this part are told about it when they start.";
const NO_DOCS = "Agents must ask this expert. This item has no docs to flag.";
const WHOLE = "Flags every doc until this expert answers. You or the foreman can still approve it.";

export function ExpertAssign({
  item,
  v,
  labels,
  expert,
  change,
  writable,
  mobile,
  onSaved,
  onGone,
  onClose,
}: {
  item: string;
  v: ItemExperts;
  labels: Record<ItemPart, string>;
  expert?: string;
  change?: AssignedExpert;
  writable: boolean;
  mobile: boolean;
  onSaved(): void;
  onGone(): void;
  onClose(): void;
}) {
  // Fixed at open: a reread never drops the chosen expert (input stays).
  const [list] = useState(() =>
    change
      ? [
          { expert: change.expert, name: change.name, agent: change.agent, model: change.model },
          ...v.choices.filter((c) => c.expert !== change.expert),
        ]
      : v.choices,
  );
  const [pick, setPick] = useState(change?.expert ?? expert ?? list[0]?.expert ?? "");
  const [part, setPart] = useState<ItemPart>(
    change && v.parts.includes(change.part) ? change.part : "whole",
  );
  const [req, setReq] = useState(change?.required ?? false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  // Same input reuses its key, so a retry is the same request.
  const last = useRef<{ input: string; key: string } | null>(null);
  const size = mobile ? "touch" : "md";
  const same =
    !!change && pick === change.expert && part === change.part && req === change.required;
  const help =
    v.parts.length === 1
      ? NO_DOCS
      : part === "whole"
        ? WHOLE
        : `Flags the ${docLabel(part).toLowerCase()} until this expert answers. You or the foreman can still approve it.`;

  const save = async () => {
    if (same) return onClose();
    const json = change
      ? { op: "change", from: change.expert, to: pick, part, required: req }
      : { op: "assign", expert: pick, part, required: req };
    const input = JSON.stringify(json);
    if (last.current?.input !== input) last.current = { input, key: newKey() };
    setBusy(true);
    setErr(null);
    const r = await call<unknown>("POST", `/api/items/${item}/experts`, {
      mutate: true,
      key: last.current.key,
      json,
    });
    setBusy(false);
    if (r.ok) return onSaved();
    const e = refusal(r.fail);
    const rule = e && "rule" in e.detail ? e.detail.rule : null;
    setErr(rule ? ruleText(rule) : (e?.message ?? "Couldn't save. Try again."));
    if (rule && typeof rule === "object" && "expert-not-assigned" in rule) onGone();
  };

  return (
    <Overlay
      title={change ? "Change assignment" : "Assign an expert"}
      summary={SUMMARY}
      size="sm"
      // A sheet with contentHeight fills the screen; the picture wants it as high as its content.
      contentHeight={!mobile}
      onClose={onClose}
      footer={[
        <Button key="cancel" variant="secondary" size={size} onClick={onClose}>
          Cancel
        </Button>,
        <Button
          key="save"
          variant="primary"
          size={size}
          disabled={!writable || busy || !pick}
          onClick={() => void save()}
        >
          {change ? "Save" : "Assign"}
        </Button>,
      ]}
    >
      <Select
        label="Expert"
        size={size}
        value={pick}
        options={list.map((c) => ({
          value: c.expert,
          label: c.name,
          avatar: logoFor(c.agent),
          helper: modelLabel(c.agent, c.model),
        }))}
        onChange={setPick}
      />
      <Select
        label="Part"
        size={size}
        value={part}
        options={v.parts.map((p) => ({ value: p, label: labels[p] }))}
        onChange={(p) => setPart(p as ItemPart)}
      />
      <Toggle label="Required" description={help} checked={req} size={size} onChange={setReq} />
      {err && (
        <p class="px-ex__err" role="alert">
          {err}
        </p>
      )}
    </Overlay>
  );
}
