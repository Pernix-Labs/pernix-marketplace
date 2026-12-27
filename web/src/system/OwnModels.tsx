import { useEffect, useState } from "preact/hooks";
import type { AgentEntryView, AgentMatrixView, OwnModelChange, OwnModelsView } from "../api";
import { agents } from "../client/assign";
import { call, type Result, refusal } from "../client/http";
import { newKey } from "../client/key";
import { addOwnModel } from "../client/settings";
import { useLive } from "../live";
import { agentLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { Skeleton } from "../ui/Skeleton";
import { TextField } from "../ui/TextField";
import { Group, Line } from "./Row";

const MODELS = "/api/settings/models";
const HELP = "Your own model names. Pernix offers them wherever you choose a model.";
const NONE_YET = "None yet";
const NOT_SAVED = "Can't save the name";
const NOT_REMOVED = "Can't remove the name";

// Same call as client/settings.ts addOwnModel, which has no remove yet.
const removeOwnModel = (b: OwnModelChange, key: string): Promise<Result<OwnModelsView>> =>
  call<OwnModelsView>("DELETE", MODELS, { json: b, key, mutate: true });

// The matrix read of assign/matrix.ts, kept out of this chunk: that module would become a new entry preload.
const useAgents = () => {
  const [s, setS] = useState<{ m: AgentMatrixView | null; failed: boolean }>({
    m: null,
    failed: false,
  });
  const load = () => {
    setS((x) => ({ ...x, failed: false }));
    void agents().then((r) =>
      setS((x) => (r.ok ? { m: r.value, failed: false } : { ...x, failed: true })),
    );
  };
  useEffect(() => {
    load();
  }, []);
  return { ...s, retry: load };
};

export function OwnModels({ mobile }: { mobile: boolean }) {
  const { writable } = useLive();
  const { m, failed, retry } = useAgents();
  if (!m)
    return (
      <Group id="px-set-models" title="Models" help={HELP} busy={!failed}>
        {failed ? (
          <Line
            tone="error"
            alert
            actions={
              <Button size={mobile ? "touch" : "sm"} aria-label="Retry models" onClick={retry}>
                Retry
              </Button>
            }
          >
            Can't load the models.
          </Line>
        ) : (
          <Skeleton />
        )}
      </Group>
    );
  const owned = m.agents.filter((a) => a.own);
  if (owned.length === 0) return null;
  return (
    <Group id="px-set-models" title="Models" help={HELP}>
      {owned.map((a) => (
        <OwnAgent key={a.name} agent={a} mobile={mobile} writable={writable} onChanged={retry} />
      ))}
    </Group>
  );
}

function OwnAgent({
  agent,
  mobile,
  writable,
  onChanged,
}: {
  agent: AgentEntryView;
  mobile: boolean;
  writable: boolean;
  onChanged: () => void;
}) {
  const own = agent.own;
  const label = agentLabel(agent.name);
  const names = agent.models.filter((x) => x.saved).map((x) => x.id);
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const size = mobile ? "touch" : "md";
  if (!own) return null;

  const add = async () => {
    const typed = text.trim();
    if (!typed || busy) return;
    setBusy(true);
    setError(undefined);
    const r = await addOwnModel({ agent: agent.name, name: typed }, newKey());
    setBusy(false);
    if (!r.ok) {
      setError(refusal(r.fail) ? `${label} takes ${own.hint}` : NOT_SAVED);
      return;
    }
    setText("");
    onChanged();
  };
  const remove = async (name: string) => {
    setError(undefined);
    const r = await removeOwnModel({ agent: agent.name, name }, newKey());
    if (!r.ok) {
      setError(NOT_REMOVED);
      return;
    }
    onChanged();
  };

  return (
    <div class="px-set__models">
      <h3 class="px-set__model-agent">{label}</h3>
      <div>
        {names.length > 0 ? (
          <ul class="px-set__list">
            {names.map((n) => (
              <li key={n} class="px-set__row">
                <div class="px-set__main">
                  <div class="px-set__text">{n}</div>
                  <div class="px-set__control">
                    <IconButton
                      icon="close"
                      label={`Remove ${n}`}
                      size={size}
                      disabled={!writable || busy}
                      onClick={() => void remove(n)}
                    />
                  </div>
                </div>
              </li>
            ))}
          </ul>
        ) : (
          <p class="px-set__help">{NONE_YET}</p>
        )}
        <form
          class="px-set__model-add"
          onSubmit={(e) => {
            e.preventDefault();
            void add();
          }}
        >
          <TextField
            label={`New ${label} model`}
            placeholder={own.placeholder}
            value={text}
            error={error}
            size={size}
            disabled={!writable}
            onInput={(e) => {
              setText(e.currentTarget.value);
              setError(undefined);
            }}
          />
          <Button type="submit" size={size} disabled={!writable || busy}>
            Add
          </Button>
        </form>
      </div>
    </div>
  );
}
