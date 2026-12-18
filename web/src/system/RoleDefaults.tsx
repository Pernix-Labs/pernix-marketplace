import { useEffect, useRef, useState } from "preact/hooks";
import type { AgentRole, ProjectView, ProjectWriteResult, RoleAgents, SetRoleAgent } from "../api";
import type { Saved } from "../assign/matrix";
import { refusalText } from "../assign/model";
import { inherited, ROLES, type RoleRow, RoleRows, toEntry, toSaved } from "../assign/RoleRows";
import { newKey } from "../client/key";
import {
  projectRoleAgents,
  roleAgents,
  setProjectRoleAgent,
  setRoleAgent,
} from "../client/settings";
import { onResync, useLive } from "../live";
import { RECONNECT } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toasts";
import { retryOnce } from "./model";

const ALL = "All of Pernix";
const NO_REPO = "No repo of this project is open on this machine.";

type Got = { scope: string; all: RoleAgents; project: ProjectView | null };

export function rowsOf({ scope, all, project }: Got): RoleRow[] {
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
        : inherited(g ? "global" : "built-in"),
    };
  });
}

export function RoleDefaults({ mobile }: { mobile: boolean }) {
  const { writable, system } = useLive();
  const [scope, setScope] = useState("");
  const [got, setGot] = useState<Got | null>(null);
  const [failed, setFailed] = useState(false);
  const [partial, setPartial] = useState<{ scope: string; text: string } | null>(null);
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

  const save = async (role: AgentRole, next: Saved | null) => {
    const b: SetRoleAgent = { role, entry: toEntry(next) };
    const key = newKey();
    const r = await retryOnce<RoleAgents | ProjectWriteResult>(() =>
      scope ? setProjectRoleAgent(scope, b, key) : setRoleAgent(b, key),
    );
    if (!r.ok) {
      toast("error", refusalText(r.fail, "Couldn't save. Try again."));
      return false;
    }
    await read.current();
    if ("summary" in r.value) {
      const { held, repos, summary } = r.value;
      toast("success", summary);
      setPartial(held < repos ? { scope, text: summary } : null);
    } else toast("success", next ? "Agent saved." : "Agent cleared.");
    return true;
  };

  const names = [...new Set(system?.projects?.map((r) => r.name))].sort((a, b) =>
    a.localeCompare(b),
  );
  const view = got?.scope === scope ? got : null;
  const noRepo = view?.project?.repos === 0;
  return (
    <section class="px-sys__card px-sys__card--wide" aria-labelledby="px-sys-roles">
      <header class="px-sys__chead">
        <h2 id="px-sys-roles" class="px-sys__ctitle">
          Default agents
        </h2>
      </header>
      <p class="px-sys__caption">
        The agent, model and effort each role starts with. A project can have its own, and an item
        can have its own.
      </p>
      <Select
        label="Applies to"
        size={mobile ? "touch" : "md"}
        options={[{ value: "", label: ALL }, ...names.map((n) => ({ value: n, label: n }))]}
        value={scope}
        onChange={setScope}
      />
      {failed && (
        <div role="alert" class="px-sys__limitact">
          <p class="px-sys__hint">Couldn't read the default agents.</p>
          <Button size={mobile ? "touch" : "sm"} onClick={() => void read.current()}>
            Retry
          </Button>
        </div>
      )}
      {partial?.scope === scope && (
        <Banner tone="info" size={mobile ? "mobile" : "desktop"} title={partial.text} />
      )}
      {noRepo && <p class="px-sys__hint">{NO_REPO}</p>}
      {view ? (
        <RoleRows
          rows={rowsOf(view)}
          where={scope || "all of Pernix"}
          edit
          off={!writable ? RECONNECT : noRepo ? NO_REPO : undefined}
          save={save}
        />
      ) : (
        !failed && (
          <div aria-hidden="true">
            <Skeleton />
            <Skeleton />
          </div>
        )
      )}
    </section>
  );
}
