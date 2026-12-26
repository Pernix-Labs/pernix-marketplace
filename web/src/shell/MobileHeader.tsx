import { openMessage, prefetchForm } from "../form/lazy";
import { useLive } from "../live";
import { barControl, shownProjects } from "../pause/lazy";
import { goBack, navigate, useRoute } from "../router";
import { Connection, type ConnectionState } from "../ui/Connection";
import { Copyable } from "../ui/Copyable";
import { IconButton } from "../ui/IconButton";
import { AvatarMenu } from "./AvatarMenu";
import { HeaderSlot } from "./HeaderSlot";
import { useKeys } from "./keys";
import { Brand } from "./TopBar";

export type MobileHeaderProps =
  | { variant: "none" }
  | { variant: "root"; connection: ConnectionState; ready: boolean }
  | { variant: "detail"; id: string; fallback: string }
  | { variant: "form"; title: string; fallback: string };

/** An item page opens `to` (the board); a form goes back in history when it came from an in-app entry. */
const Back = ({ to, inHistory = false }: { to: string; inHistory?: boolean }) => (
  <IconButton
    icon="chevron-left"
    label="Back"
    size="touch"
    onClick={() => (inHistory ? goBack(to) : navigate(to))}
  />
);

export function MobileHeader(props: MobileHeaderProps) {
  const { login, board, system } = useLive();
  const m = useRoute();
  const k = useKeys();
  const { open, ...bar } = barControl(board, system, shownProjects(m, board, system));
  switch (props.variant) {
    case "none":
      return (
        <div class="px-mhead">
          <Brand sub={false} />
        </div>
      );
    case "root":
      return (
        <div class="px-mhead">
          <Brand sub={false} />
          <div class="px-mhead__end">
            <Connection state={props.connection} />
            <IconButton {...bar} size="touch" disabled={!props.ready} onClick={open} />
            <IconButton
              icon="plus"
              label="New item"
              size="touch"
              disabled={!props.ready}
              {...k("new-item")}
              onClick={() => openMessage("new-item")}
              onPointerEnter={prefetchForm}
              onFocus={prefetchForm}
            />
            <AvatarMenu login={login} />
          </div>
        </div>
      );
    case "detail":
      return (
        <div class="px-mhead px-mhead--back">
          <Back to={props.fallback} />
          <Copyable text={props.id}>
            <span class="px-mhead__id">{props.id}</span>
          </Copyable>
          <HeaderSlot />
        </div>
      );
    case "form":
      return (
        <div class="px-mhead px-mhead--back">
          <Back to={props.fallback} inHistory />
          <span class="px-mhead__title">{props.title}</span>
        </div>
      );
  }
}
