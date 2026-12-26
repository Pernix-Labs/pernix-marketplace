import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { AgentRole, ProjectView, ProjectWriteResult, RoleAgents, SetRoleAgent } from "../api";
import type { Saved } from "../assign/matrix";
import { refusalText } from "../assign/model";
import { AgentDialog, ROLES, type RoleRow, shortOf, toEntry, toSaved } from "../assign/RoleRows";
import { EffortIcon } from "../board/glyphs";
import { newKey } from "../client/key";
import {
  projectRoleAgents,
  roleAgents,
  setProjectRoleAgent,
  setRoleAgent,
} from "../client/settings";
import { onResync, useLive } from "../live";
import { agentLabel, modelLabel } from "../text/labels";
import { ROLE_NAMES } from "../text/roles";
import { RECONNECT } from "../threads/title";
import { Avatar, logoFor } from "../ui/Avatar";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Select } from "../ui/Select";
import { toast } from "../ui/toasts";
import { AiHelp } from "./AiHelp";
import { retryOnce } from "./model";

const ALL = "All of Pernix";
const NO_REPO = "No repo of this project is open on this machine.";
const SETTINGS_USED_FROM = "Used from the next start. A running agent does not change.";

type Got = { scope: string; all: RoleAgents; project: ProjectView | null };
type Agent = RoleRow & { fallback: Saved };

export function rowsOf({ scope, all, project }: Got): Agent[] {
  return ROLES.map((role) => {
    const p = project?.roleAgents?.find((r) => r.role === role)?.entry;
    const g = all.roleAgents.find((r) => r.role === role)?.entry;
    const own = !!(scope ? p : g);
    return {
      role,
      entry: toSaved(p ?? g ?? all.builtIn),
      own,
      from: own
        ? `Set for ${scope ? "this project" : "all of Pernix"}`
        : g
          ? "From all of Pernix"
          : "Built-in default",
      fallback: toSaved(scope ? (g ?? all.builtIn) : all.builtIn),
    };
  });
}

export function RoleDefaults({
  mobile,
  Group,
  Line,
  grey,
  focusHead,
}: {
  mobile: boolean;
  Group: typeof import("./Row").Group;
  Line: typeof import("./Row").Line;
  grey: ComponentChildren;
  focusHead: boolean;
}) {
  const { writable, conn, system } = useLive();
  const [scope, setScope] = useState("");
  const [got, setGot] = useState<Got | null>(null);
  const [failed, setFailed] = useState(false);
  const [partial, setPartial] = useState<Record<string, string>>({});
  const [ask, setAsk] = useState<Agent | null>(null);
  const [focus, setFocus] = useState<{ sel: string } | null>(focusHead ? { sel: "h2" } : null);
  const read = useRef<() => Promise<void>>(async () => {});
  useEffect(() => {
    let alive = true;
    let last = 0;
    const run = async () => {
      const at = ++last;
      const [all, p] = await Promise.all([roleAgents(), scope ? projectRoleAgents(scope) : null]);
      if (!alive || at !== last) return;
      const ok = all.ok && (!p || p.ok);
      setFailed(!ok);
      if (ok) setGot({ scope, all: all.value, project: p?.ok ? p.value : null });
    };
    read.current = run;
    void run();
    const off = onResync(() => void run());
    addEventListener("px-project", run);
    return () => {
      alive = false;
      off();
      removeEventListener("px-project", run);
    };
  }, [scope]);

  const save = async (role: AgentRole, next: Saved | null): Promise<true | string> => {
    const b: SetRoleAgent = { role, entry: toEntry(next) };
    const key = newKey();
    const r = await retryOnce<RoleAgents | ProjectWriteResult>(() =>
      scope ? setProjectRoleAgent(scope, b, key) : setRoleAgent(b, key),
    );
    if (!r.ok) return refusalText(r.fail, "Couldn't save. Try again.");
    await read.current();
    if ("summary" in r.value) {
      const { held, repos, summary } = r.value;
      toast("success", summary);
      setPartial((p) => ({ ...p, [scope]: held < repos ? summary : "" }));
    } else toast("success", next ? "Agent saved." : "Agent cleared.");
    return true;
  };

  const names = [...new Set(system?.projects?.map((r) => r.name))].sort((a, b) =>
    a.localeCompare(b),
  );
  const view = got?.scope === scope ? got : null;
  const rows = view ? rowsOf(view) : [];
  const count = rows.filter((r) => r.own).length;
  const noRepo = view?.project?.repos === 0;
  const off = !writable ? RECONNECT : noRepo ? NO_REPO : undefined;
  const close = () => {
    if (ask) setFocus({ sel: `[data-role="${ask.role}"] button` });
    setAsk(null);
  };
  const help = [
    "What each role starts with.",
    count
      ? `${count} of ${ROLES.length} ${count === 1 ? "is" : "are"} set for ${scope ? "this project" : "all of Pernix"}.`
      : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <Group
      id="px-set-agents"
      title="Default agents"
      help={help}
      side={
        <Select
          label="Applies to"
          size={mobile ? "touch" : "md"}
          disabled={!got || conn === "offline"}
          options={[{ value: "", label: ALL }, ...names.map((n) => ({ value: n, label: n }))]}
          value={scope}
          onChange={setScope}
        />
      }
      busy={!view && !failed}
      focus={focus}
    >
      {failed && writable && (
        <Line
          tone="error"
          alert
          actions={
            <Button
              size={mobile ? "touch" : "sm"}
              aria-label="Retry default agents"
              onClick={() => void read.current()}
            >
              Retry
            </Button>
          }
        >
          Can't load the default agents.
        </Line>
      )}
      {partial[scope] && (
        <Banner tone="info" size={mobile ? "mobile" : "desktop"} title={partial[scope]} />
      )}
      {noRepo && <p class="px-set__help">{NO_REPO}</p>}
      {view ? (
        <ul class="px-set__list">
          {rows.map((r) => {
            const name = ROLE_NAMES[r.role];
            const { agent, model, effort } = r.entry;
            const ident = [agentLabel(agent), model, effort && `effort ${effort}`]
              .filter(Boolean)
              .join(", ");
            return (
              <li
                key={r.role}
                class={r.own ? "px-set__role px-set__role--own" : "px-set__role"}
                data-role={r.role}
              >
                <span class="px-set__rname">{name}</span>
                <span class="px-set__model" title={ident}>
                  <span aria-hidden="true" class="px-set__agent">
                    <Avatar name={agentLabel(agent)} agent={logoFor(agent)} size="sm" />
                    {modelLabel(agent, model)}
                  </span>
                  <span class="px-sr-only">{ident}</span>
                </span>
                <span class="px-set__effort" aria-hidden="true">
                  {effort && (
                    <>
                      <EffortIcon level={effort} />
                      <span>{effort}</span>
                    </>
                  )}
                </span>
                <span class="px-set__src">
                  <span class={r.own ? "px-set__own" : "px-set__inh"}>{r.from}</span>
                  {r.own && <span class="px-set__default">Default: {shortOf(r.fallback)}</span>}
                </span>
                <span class="px-set__act">
                  <Button
                    size={mobile ? "touch" : "sm"}
                    aria-label={`Change ${name} agent`}
                    aria-haspopup="dialog"
                    disabled={!!off}
                    title={off}
                    onClick={() => setAsk(r)}
                  >
                    Change
                  </Button>
                </span>
              </li>
            );
          })}
        </ul>
      ) : (
        !(failed && writable) && grey
      )}
      <AiHelp mobile={mobile} writable={writable} Line={Line} />
      {ask && (
        <AgentDialog
          row={ask}
          where={scope || "all of Pernix"}
          body={SETTINGS_USED_FROM}
          fallback={ask.fallback}
          save={save}
          onClose={close}
        />
      )}
    </Group>
  );
}
