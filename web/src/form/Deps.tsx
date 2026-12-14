import { useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Board, BoardEntry, ItemView, Until } from "../api";
import { matchesText } from "../board/filters";
import { Link } from "../router";
import { type Seg, statusText } from "../text/labels";
import { BottomSheet } from "../ui/BottomSheet";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { Icon } from "../ui/Icon";
import { IconButton } from "../ui/IconButton";
import { Menu } from "../ui/Menu";
import { useMobile } from "../ui/media";
import { Popover } from "../ui/Popover";
import { Select, type SelectOption } from "../ui/Select";
import { StatusChip } from "../ui/StatusChip";
import { Segs } from "../ui/TermLink";
import { TextField } from "../ui/TextField";
import type { Dep } from "./state";
import {
  ADD_DEP,
  BLOCKED,
  DEPS_EMPTY,
  GATE_POINT,
  gateHelper,
  NO_ITEMS,
  NO_MATCH,
  NOT_LOADED,
  REMOVE_DEP,
  untilLabel,
} from "./text";
import "./deps.css";

const UNTILS: Until[] = ["start", "implement", "merge"];
const GATES: SelectOption[] = UNTILS.map((u) => ({ value: u, label: untilLabel(u) }));

export const candidates = (entries: BoardEntry[], self: string | null, deps: Dep[]) =>
  entries.filter((e) => e.id !== self && !deps.some((d) => d.target === e.id));

export const matching = (entries: BoardEntry[], q: string) =>
  entries.filter((e) => matchesText(e, q));

export const blockedOn = (view: ItemView | null, target: string) =>
  !!view?.flags.some(
    (f) =>
      f.kind === "blocked" &&
      typeof f.reason === "object" &&
      "dependency" in f.reason &&
      f.reason.dependency.target === target,
  );

export const depHelper = (view: ItemView | null, d: Dep): Seg[] => [
  ...(blockedOn(view, d.target) ? [BLOCKED] : []),
  ...gateHelper(d.until, d.target),
];

export type DepsProps = {
  deps: Dep[];
  onChange: (deps: Dep[]) => void;
  board: Board | null;
  view: ItemView | null;
  self: string | null;
  errors: Record<string, Seg[]>;
  readOnly: boolean;
};

export function Deps({ deps, onChange, board, view, self, errors, readOnly }: DepsProps) {
  const mobile = useMobile();
  const [picking, setPicking] = useState(false);
  const [focusSel, setFocusSel] = useState<string | null>(null);
  const add = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const entries = board?.entries ?? [];

  // Runs after the picker's or menu's own cleanup, so this target wins, but before a later popup opens.
  useLayoutEffect(() => {
    if (focusSel === null) return;
    list.current?.querySelector<HTMLElement>(focusSel)?.focus();
    setFocusSel(null);
  }, [focusSel]);
  const row = (t: string) => `[data-dep="${CSS.escape(t)}"]`;

  const pick = (target: string) => {
    onChange([...deps, { target, until: "start" }]);
    setPicking(false);
    setFocusSel(`${row(target)} .px-select`);
  };
  // R13.4: the removed row held the menu's opener; focus the next row's More, else Add dependency.
  const remove = (i: number) => {
    const next = deps[i + 1] ?? deps[i - 1];
    onChange(deps.filter((_, j) => j !== i));
    setFocusSel(
      next ? `${row(next.target)} .px-deps-form__more button` : ".px-deps-form__add button",
    );
  };

  return (
    <div class="px-deps-form" ref={list}>
      {deps.length === 0 && <p class="px-deps-form__empty">{DEPS_EMPTY}</p>}
      {deps.map((d, i) => (
        <DepRow
          key={d.target}
          dep={d}
          title={entries.find((e) => e.id === d.target)?.title}
          helper={depHelper(view, d)}
          error={errors[d.target]}
          readOnly={readOnly}
          touch={mobile}
          onUntil={(until) => onChange(deps.map((x) => (x === d ? { ...x, until } : x)))}
          onRemove={() => remove(i)}
        />
      ))}
      {!readOnly && (
        <div class="px-deps-form__add">
          <Button
            ref={add}
            size={mobile ? "touch" : "sm"}
            aria-haspopup="dialog"
            aria-expanded={picking}
            onClick={() => setPicking((p) => !p)}
          >
            {ADD_DEP}
          </Button>
          {picking && (
            <Picker
              entries={board && candidates(entries, self, deps)}
              opener={add}
              onPick={pick}
              onClose={() => setPicking(false)}
            />
          )}
        </div>
      )}
    </div>
  );
}

function DepRow({
  dep,
  title,
  helper,
  error,
  readOnly,
  touch,
  onUntil,
  onRemove,
}: {
  dep: Dep;
  title: string | undefined;
  helper: Seg[];
  error: Seg[] | undefined;
  readOnly: boolean;
  touch: boolean;
  onUntil: (u: Until) => void;
  onRemove: () => void;
}) {
  const [menu, setMenu] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  return (
    <div class="px-deps-form__dep" data-dep={dep.target}>
      <div class="px-deps-form__row">
        <Copyable text={dep.target}>
          <Link class="px-deps-form__cite" href={`/items/${dep.target}`}>
            <Icon name="link" />
            {dep.target}
          </Link>
        </Copyable>
        <span class="px-deps-form__title">{title}</span>
        {!readOnly && (
          <span class="px-deps-form__more">
            <IconButton
              ref={more}
              icon="more"
              size={touch ? "touch" : "sm"}
              label={`More for ${dep.target}`}
              aria-haspopup="menu"
              aria-expanded={menu}
              onClick={() => setMenu((m) => !m)}
            />
            {menu && (
              <Menu
                label={dep.target}
                opener={more}
                onClose={() => setMenu(false)}
                groups={[{ items: [{ label: REMOVE_DEP, onSelect: onRemove }] }]}
              />
            )}
          </span>
        )}
      </div>
      <Select
        label={GATE_POINT}
        helper={<Segs segs={helper} />}
        error={error && <Segs segs={error} />}
        options={GATES}
        value={dep.until}
        size={touch ? "touch" : "md"}
        readOnly={readOnly}
        onChange={(v) => onUntil(v as Until)}
      />
    </div>
  );
}

export function Picker({
  entries,
  opener,
  onPick,
  onClose,
}: {
  /** null: the board is not read yet. */
  entries: BoardEntry[] | null;
  opener: { current: HTMLElement | null };
  onPick: (target: string) => void;
  onClose: () => void;
}) {
  const mobile = useMobile();
  const id = useId();
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const shown = matching(entries ?? [], q);
  const active = Math.min(at, shown.length - 1);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = shown.length;
      if (n) setAt((active + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
    } else if (e.key === "Enter" && shown[active]) {
      e.preventDefault();
      onPick(shown[active].id);
    }
  };

  const body = (
    <div class="px-deps-pick">
      <TextField
        label={ADD_DEP}
        size={mobile ? "touch" : "md"}
        value={q}
        aria-controls={id}
        aria-activedescendant={shown[active] ? `${id}-${active}` : undefined}
        onInput={(e) => {
          setQ(e.currentTarget.value);
          setAt(0);
        }}
        onKeyDown={onKeyDown}
      />
      {shown.length ? (
        <div class="px-deps-pick__list" id={id} role="listbox" aria-label={ADD_DEP}>
          {shown.map((e, i) => (
            // biome-ignore lint/a11y/useKeyWithClickEvents: keys go through the filter field (aria-activedescendant)
            <div
              key={e.id}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === active}
              tabIndex={-1}
              class="px-deps-pick__item"
              onClick={() => onPick(e.id)}
            >
              <span class="px-deps-pick__id">{e.id}</span>
              <span class="px-deps-pick__title">{e.title}</span>
              <StatusChip status={e.status} label={statusText(e.status, e.outcome)} />
            </div>
          ))}
        </div>
      ) : (
        <p class="px-deps-pick__none">
          {!entries ? NOT_LOADED : entries.length ? NO_MATCH : NO_ITEMS}
        </p>
      )}
    </div>
  );

  return mobile ? (
    <BottomSheet title={ADD_DEP} opener={opener.current} onClose={onClose}>
      {body}
    </BottomSheet>
  ) : (
    <Popover label={ADD_DEP} opener={opener} onClose={onClose}>
      {body}
    </Popover>
  );
}
