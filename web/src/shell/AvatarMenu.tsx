import { useCallback, useRef, useState } from "preact/hooks";
import { copyPernixOpen, isRemote } from "../pages/Open";
import { setTheme, type Theme, useTheme } from "../theme";
import { Avatar } from "../ui/Avatar";
import { Menu } from "../ui/Menu";

const THEMES: [Theme, string][] = [
  ["light", "Light"],
  ["dark", "Dark"],
  ["system", "System"],
];

export function AvatarMenu({ login }: { login: string | null }) {
  const [open, setOpen] = useState(false);
  const theme = useTheme();
  const close = useCallback(() => setOpen(false), []);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <div class="px-avatarmenu">
      <button
        ref={button}
        type="button"
        class="px-avatarmenu__btn"
        aria-label="Account menu"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <Avatar name={(login?.[0] ?? "Y").toUpperCase()} />
      </button>
      {open && (
        <Menu
          label="Account menu"
          onClose={close}
          opener={button}
          groups={[
            {
              label: "Theme",
              items: THEMES.map(([t, label]) => ({
                label,
                checked: theme === t,
                onSelect: () => setTheme(t),
              })),
            },
            ...(isRemote()
              ? []
              : [
                  { items: [{ label: "Copy pernix open", onSelect: () => void copyPernixOpen() }] },
                ]),
          ]}
        />
      )}
    </div>
  );
}
