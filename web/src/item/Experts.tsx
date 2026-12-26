import "./experts.css";
import { useEffect, useState } from "preact/hooks";
import type { AssignedExpert, ExpertAvailability, ItemPart, SuggestedExpert } from "../api";
import { call, refusal } from "../client/http";
import { useItemExperts, useLive } from "../live";
import { Link } from "../router";
import { agentLabel } from "../text/labels";
import { ROLE_NAMES } from "../text/roles";
import { RECONNECT, readOnlyText } from "../threads/title";
import { hhmm } from "../time";
import { Avatar } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import type { PartProps } from "./panels";

type Availability = Partial<Record<string, ExpertAvailability>>;

const TITLE = "Experts";
const NONE_ASSIGNED = "No experts assigned.";
const ALL_ASSIGNED = "All experts are assigned.";
const LOAD_FAILED = "Can't load the experts.";

const PART: Record<ItemPart, string> = {
  whole: "Whole item",
  requirements: `Requirements · ${ROLE_NAMES.product}`,
  design: `Design · ${ROLE_NAMES.architect}`,
  "test-cases": `Test cases · ${ROLE_NAMES.qa}`,
  tasks: `Tasks · ${ROLE_NAMES.teamlead}`,
};

// Same texts as Settings' `markText`; not imported, because that module is Settings' whole group.
const cantRun = (state: ExpertAvailability | undefined, agent: string): string | null => {
  if (state === "signed-out")
    return `Can't run: ${agentLabel(agent)} is signed out on this computer`;
  if (state === "not-installed")
    return `Can't run: ${agentLabel(agent)} is not installed on this computer`;
  return null;
};

function useAvailability(): Availability {
  const [a, setA] = useState<Availability>({});
  useEffect(() => {
    void call<Availability>("GET", "/api/experts/availability").then((r) => r.ok && setA(r.value));
  }, []);
  return a;
}

function askedText(a: AssignedExpert): string {
  const k = a.asked;
  if (k.count === 0) return "Not asked yet";
  const by =
    k.lastRole && k.lastAt !== null
      ? ` · last by ${ROLE_NAMES[k.lastRole]} at ${hhmm(k.lastAt)}`
      : "";
  return `Asked ${k.count} ${k.count === 1 ? "time" : "times"}${by}`;
}

export function Experts({ view }: PartProps) {
  const { v, failed, reload } = useItemExperts(view.id);
  const avail = useAvailability();
  const { writable, system } = useLive();
  const mobile = useMobile();
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const size = mobile ? "touch" : "sm";

  if (!v)
    return failed ? (
      <section class="px-panel px-ex" aria-label={TITLE}>
        <p class="px-ex__err" role="alert">
          {LOAD_FAILED}{" "}
          <Button variant="secondary" size={size} onClick={reload}>
            Retry
          </Button>
        </p>
      </section>
    ) : (
      <section class="px-panel px-ex" aria-label={TITLE} aria-busy="true">
        <Skeleton />
      </section>
    );

  const closed = view.status === "done" || view.status === "abandoned";
  const off = readOnlyText(view, system) ?? (writable ? undefined : RECONNECT);
  const live = v.assigned.some((a) => a.state === "here");
  const none = v.choices.length === 0 && !live;
  const allAssigned = v.choices.length === 0 && live;
  const suggested: SuggestedExpert[] = closed ? [] : v.suggested;
  const assignOff = off ?? (allAssigned ? ALL_ASSIGNED : undefined);

  // Task 6 opens the Assign and Change dialog here; `change` names the row to change.
  const openAssign = (_change?: string) => {};

  const unassign = async (expert: string) => {
    setBusy(expert);
    setErr(null);
    const r = await call<unknown>("POST", `/api/items/${view.id}/experts`, {
      mutate: true,
      json: { op: "unassign", expert },
    });
    setBusy(null);
    if (!r.ok) setErr(refusal(r.fail)?.message ?? "Couldn't save.");
    reload();
  };

  const buttons = (a: AssignedExpert) =>
    closed ? null : (
      <div class="px-ex__btns">
        {a.state === "here" && (
          <Button
            variant="secondary"
            size={size}
            disabled={!!off}
            onClick={() => openAssign(a.expert)}
          >
            Change
          </Button>
        )}
        <Button
          variant="secondary"
          size={size}
          disabled={!!off || busy === a.expert}
          onClick={() => void unassign(a.expert)}
        >
          Unassign
        </Button>
      </div>
    );

  return (
    <section class="px-panel px-ex" aria-label={TITLE}>
      <header class="px-panel__head">
        <h2 class="px-panel__title">{TITLE}</h2>
      </header>
      <div class="px-ex__group">
        <h3 class="px-ex__head">
          Assigned
          {v.assigned.length > 0 && <span class="px-ex__count">{v.assigned.length}</span>}
        </h3>
        {v.assigned.length === 0 ? (
          <p class="px-ex__empty">{NONE_ASSIGNED}</p>
        ) : (
          <ul class="px-ex__list">
            {v.assigned.map((a) => {
              const mark = a.state === "here" ? cantRun(avail[a.agent], a.agent) : null;
              return (
                <li key={a.expert} class="px-ex__row" data-expert={a.expert}>
                  <Avatar name={a.agent} agent={a.agent} size="sm" />
                  <div class="px-ex__text">
                    <span class="px-ex__name">{a.name}</span>
                    <span class="px-ex__meta">
                      {agentLabel(a.agent)} · {PART[a.part]}
                    </span>
                    {a.state === "removed-project" ? (
                      <span class="px-ex__meta">Removed from the project</span>
                    ) : (
                      <span class="px-ex__meta">{askedText(a)}</span>
                    )}
                    {mark && <span class="px-ex__mark">{mark}</span>}
                  </div>
                  {buttons(a)}
                </li>
              );
            })}
          </ul>
        )}
      </div>
      {suggested.length > 0 && (
        <div class="px-ex__group">
          <h3 class="px-ex__head">
            Suggested<span class="px-ex__count">{suggested.length}</span>
          </h3>
          <ul class="px-ex__list">
            {suggested.map((s) => (
              <li key={s.expert} class="px-ex__row px-ex__row--sug" data-suggested={s.expert}>
                <Avatar name={s.agent} agent={s.agent} size="sm" />
                <div class="px-ex__text">
                  <span class="px-ex__name">{s.name}</span>
                  <span class="px-ex__meta">{`The ${s.reason.in} mentions ${s.reason.word}.`}</span>
                </div>
                <div class="px-ex__btns">
                  <Button
                    variant="secondary"
                    size={size}
                    disabled={!!off}
                    onClick={() => openAssign()}
                  >
                    Assign
                  </Button>
                </div>
              </li>
            ))}
          </ul>
        </div>
      )}
      {err && (
        <p class="px-ex__err" role="alert">
          {err}
        </p>
      )}
      {none ? (
        <p class="px-ex__empty">
          No experts yet. Add one in <Link href="/settings#px-set-experts">Settings</Link>.
        </p>
      ) : (
        !closed && (
          <div class="px-ex__foot">
            <Button
              variant="secondary"
              size={size}
              disabled={!!assignOff}
              onClick={() => openAssign()}
            >
              Assign an expert
            </Button>
            {assignOff && <p class="px-ex__empty">{assignOff}</p>}
          </div>
        )
      )}
    </section>
  );
}
