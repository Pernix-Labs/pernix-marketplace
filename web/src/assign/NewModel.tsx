import { useContext, useState } from "preact/hooks";
import type { OwnModelView } from "../api";
import { refusal } from "../client/http";
import { newKey } from "../client/key";
import { addOwnModel } from "../client/settings";
import { agentLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { MenuClose } from "../ui/Select";
import { TextField } from "../ui/TextField";

export const NEW_MODEL = "New model";
export const NOT_SAVED = "Can't save the name";

/** D17: a typed name for an own-model agent, saved to Settings, then picked. Sits in the model menu's head. */
export function NewModel({
  agent,
  own,
  onSaved,
}: {
  agent: string;
  own: OwnModelView;
  onSaved: (name: string) => void;
}) {
  const close = useContext(MenuClose);
  const [name, setName] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const use = async () => {
    const typed = name.trim();
    if (!typed || busy) return;
    setBusy(true);
    setError(undefined);
    const r = await addOwnModel({ agent, name: typed }, newKey());
    setBusy(false);
    if (!r.ok) {
      setError(refusal(r.fail) ? `${agentLabel(agent)} takes ${own.hint}` : NOT_SAVED);
      return;
    }
    onSaved(typed);
    close();
  };
  return (
    <div class="px-newmodel">
      <TextField
        label={NEW_MODEL}
        placeholder={own.placeholder}
        value={name}
        error={error}
        onInput={(e) => {
          setName(e.currentTarget.value);
          setError(undefined);
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") return;
          e.stopPropagation();
          if (e.key !== "Enter") return;
          e.preventDefault();
          void use();
        }}
      />
      <Button size="md" disabled={busy} onClick={() => void use()}>
        Use
      </Button>
    </div>
  );
}
