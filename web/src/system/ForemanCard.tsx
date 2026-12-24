import type { ComponentChildren, RefObject } from "preact";
import { useCallback, useEffect, useState } from "preact/hooks";
import type { AgentMatrixView } from "../api";
import { agents } from "../client/assign";
import { isLocal } from "../pages/Open";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { useMobile } from "../ui/media";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import {
  chosen,
  commandOf,
  FOREMAN_HASH,
  INSTALL_HINT,
  NONE_CAN,
  ORCA_DOWN,
  ORCA_DOWN_HINT,
  options,
  PLUGIN_URL,
  READ_FAILED,
  STALE_HINT,
  typeOn,
} from "./foreman";

function useAgents() {
  const [s, setS] = useState<{ m: AgentMatrixView | null; failed: boolean }>({
    m: null,
    failed: false,
  });
  const read = useCallback(() => {
    setS((x) => ({ ...x, failed: false }));
    void agents().then((r) =>
      setS((x) => (r.ok ? { m: r.value, failed: false } : { ...x, failed: true })),
    );
  }, []);
  useEffect(read, [read]);
  return { ...s, retry: read };
}

export function ForemanCard({
  cardRef,
  host,
}: {
  cardRef: RefObject<HTMLElement | null>;
  host: string | null;
}) {
  return <ForemanView cardRef={cardRef} host={host} {...useAgents()} />;
}

export function ForemanView({
  cardRef,
  host,
  m,
  failed,
  retry,
}: {
  cardRef: RefObject<HTMLElement | null>;
  host: string | null;
  m: AgentMatrixView | null;
  failed: boolean;
  retry: () => void;
}) {
  const mobile = useMobile();
  const [kept, setKept] = useState<string | null>(null);
  const agents = m?.agents ?? [];
  const pick = m ? chosen(agents, kept) : null;
  const cmd = commandOf(pick);
  const local = isLocal();

  let body: ComponentChildren;
  if (!m && failed)
    body = (
      <>
        <p class="px-foreman__err" role="alert">
          {READ_FAILED}
        </p>
        <Button size={mobile ? "touch" : "sm"} onClick={retry}>
          Retry
        </Button>
      </>
    );
  else if (!m)
    body = (
      <div aria-busy="true">
        <Skeleton />
        <Skeleton />
      </div>
    );
  else if (m.source === "unavailable")
    body = (
      <>
        <p class="px-foreman__title">{ORCA_DOWN}</p>
        <p class="px-foreman__note">{ORCA_DOWN_HINT}</p>
      </>
    );
  else if (!cmd || !pick)
    body = (
      <>
        <p class="px-foreman__title">{NONE_CAN}</p>
        <p class="px-foreman__note">{INSTALL_HINT}</p>
      </>
    );
  else
    body = (
      <>
        {m.source === "stale" && <p class="px-foreman__note">{STALE_HINT}</p>}
        <Select
          label="Agent"
          options={options(agents)}
          value={pick}
          avatar={pick}
          size={mobile ? "touch" : "md"}
          onChange={(v) => setKept(v)}
        />
        {!local && <p class="px-foreman__note">{typeOn(host)}</p>}
        <div class="px-code px-foreman__cmd">
          {local ? (
            <Copyable key={cmd.cmd} text={cmd.cmd}>
              <code>{cmd.cmd}</code>
            </Copyable>
          ) : (
            <code>{cmd.cmd}</code>
          )}
        </div>
        {cmd.note && <p class="px-foreman__note">{cmd.note}</p>}
        <p class="px-foreman__note">
          Agent doesn't know pernix-foreman?{" "}
          <a href={PLUGIN_URL} target="_blank" rel="noopener">
            Install the Pernix plugin for it.
          </a>
        </p>
      </>
    );

  return (
    <section
      ref={cardRef}
      id={FOREMAN_HASH.slice(1)}
      class="px-set__group px-foreman"
      aria-labelledby="px-foreman-title"
      tabIndex={-1}
    >
      <div class="px-foreman__intro">
        <h2 id="px-foreman-title" class="px-set__title">
          Start a foreman
        </h2>
        <p class="px-set__help">
          The foreman starts your items and asks you when a decision is yours.
        </p>
        <ul class="px-foreman__rules">
          <li>Run the command in an Orca terminal.</li>
          <li>Be in your repo's folder or the one above it.</li>
          <li>Run one foreman only.</li>
        </ul>
      </div>
      <div class="px-foreman__pick">{body}</div>
    </section>
  );
}
