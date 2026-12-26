import { useEffect, useRef, useState } from "preact/hooks";
import type { AiHelpState, AiHelpView } from "../api";
import type { Saved } from "../assign/matrix";
import { refusalText } from "../assign/model";
import { AgentDialog, shortOf, toEntry, toSaved } from "../assign/RoleRows";
import { EffortIcon } from "../board/glyphs";
import { newKey } from "../client/key";
import { aiHelp, aiHelpState, setAiHelp } from "../client/settings";
import { onResync } from "../live";
import { agentLabel, modelLabel } from "../text/labels";
import { RECONNECT } from "../threads/title";
import { Avatar, logoFor } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { toast } from "../ui/toasts";
import { retryOnce } from "./model";
import type { Line as LineType } from "./Row";

const LINE = "Fills in the form for a new expert.";

export function markText(s: AiHelpState | null): string | null {
  const name = s && agentLabel(s.agent);
  switch (s?.state) {
    case "signed-out":
      return `Can't run: ${name} is signed out on this computer`;
    case "not-installed":
      return `Can't run: Pernix can't find ${name}`;
    case "not-offered":
      return `Can't run: AI help no longer works with ${name}`;
    default:
      return null;
  }
}

export function AiHelp({
  mobile,
  writable,
  Line,
}: {
  mobile: boolean;
  writable: boolean;
  Line: typeof LineType;
}) {
  const [view, setView] = useState<AiHelpView | null>(null);
  const [failed, setFailed] = useState(false);
  const [state, setState] = useState<AiHelpState | null>(null);
  const [ask, setAsk] = useState(false);
  const row = useRef<HTMLLIElement>(null);
  const read = useRef<() => void>(() => {});
  useEffect(() => {
    let last = 0;
    const run = () => {
      void aiHelp().then((r) => {
        setFailed(!r.ok);
        if (r.ok) setView(r.value);
      });
      // The row does not wait for the state: a sign-in check can take a while. A superseded read is dropped.
      const at = ++last;
      void aiHelpState().then((r) => {
        if (at === last) setState(r.ok ? r.value : null);
      });
    };
    read.current = run;
    run();
    return onResync(run);
  }, []);

  const save = async (_: unknown, next: Saved | null): Promise<true | string> => {
    const key = newKey();
    const r = await retryOnce<AiHelpView>(() => setAiHelp({ entry: toEntry(next) }, key));
    if (!r.ok) return refusalText(r.fail, "Couldn't save. Try again.");
    setView(r.value);
    read.current();
    toast("success", next ? "Agent saved." : "Agent cleared.");
    return true;
  };
  const close = () => {
    setAsk(false);
    row.current?.querySelector<HTMLElement>("button")?.focus();
  };

  const loadFailed = failed && writable;
  const off = !writable ? RECONNECT : undefined;
  const own = !!view?.entry;
  const shown = view && toSaved(view.entry ?? view.builtIn);
  // The mark is about the agent shown: a read for another agent says nothing about this row.
  const mark = shown && state?.agent === shown.agent ? markText(state) : null;
  const ident = shown
    ? [agentLabel(shown.agent), shown.model, shown.effort && `effort ${shown.effort}`]
        .filter(Boolean)
        .join(", ")
    : undefined;
  return (
    <>
      {loadFailed && (
        <Line
          tone="error"
          alert
          actions={
            <Button
              size={mobile ? "touch" : "sm"}
              aria-label="Retry AI help"
              onClick={() => read.current()}
            >
              Retry
            </Button>
          }
        >
          Can't load AI help.
        </Line>
      )}
      {view && shown && (
        <ul class="px-set__list">
          <li
            ref={row}
            class={own ? "px-set__role px-set__role--own" : "px-set__role"}
            data-ai-help=""
          >
            <span class="px-set__rname">AI help</span>
            <span class="px-set__model" title={ident}>
              <span aria-hidden="true" class="px-set__agent">
                <Avatar name={agentLabel(shown.agent)} agent={logoFor(shown.agent)} size="sm" />
                {modelLabel(shown.agent, shown.model)}
              </span>
              <span class="px-sr-only">{ident}</span>
            </span>
            <span class="px-set__effort" aria-hidden="true">
              {shown.effort && (
                <>
                  <EffortIcon level={shown.effort} />
                  <span>{shown.effort}</span>
                </>
              )}
            </span>
            <span class="px-set__src">
              <span class={own ? "px-set__own" : "px-set__inh"}>
                {own ? "Set for all of Pernix" : "Built-in default"}
              </span>
              {own && (
                <span class="px-set__default">Default: {shortOf(toSaved(view.builtIn))}</span>
              )}
            </span>
            <span class="px-set__ainote">
              {LINE}
              {mark && <span class="px-set__ai-mark">{mark}</span>}
            </span>
            <span class="px-set__act">
              <Button
                size={mobile ? "touch" : "sm"}
                aria-label="Change AI help agent"
                aria-haspopup="dialog"
                disabled={!!off}
                title={off}
                onClick={() => setAsk(true)}
              >
                Change
              </Button>
            </span>
          </li>
        </ul>
      )}
      {ask && view && (
        <AgentDialog
          title="Agent for AI help"
          row={{ entry: shown ?? toSaved(view.builtIn), own }}
          where="all of Pernix"
          body={LINE}
          only={view.agents}
          fallback={toSaved(view.builtIn)}
          save={save}
          onClose={close}
        />
      )}
    </>
  );
}
