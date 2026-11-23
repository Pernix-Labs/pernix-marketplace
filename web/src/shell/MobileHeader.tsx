import { prefetchForm } from "../form/lazy";
import { navigate } from "../router";
import { Connection, type ConnectionState } from "../ui/Connection";
import { IconButton } from "../ui/IconButton";
import { HeaderSlot } from "./HeaderSlot";
import { Brand } from "./TopBar";

export type MobileHeaderProps =
  | { variant: "none" }
  | { variant: "root"; connection: ConnectionState; ready: boolean }
  | { variant: "detail"; id: string }
  | { variant: "form"; title: string };

/** In-app entry goes back in history; a direct load has nothing to go back to. */
function back() {
  if (history.state?.px) history.back();
  else navigate("/board");
}

const Back = () => <IconButton icon="chevron-left" label="Back" size="touch" onClick={back} />;

export function MobileHeader(props: MobileHeaderProps) {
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
            <IconButton
              icon="plus"
              label="New item"
              size="touch"
              disabled={!props.ready}
              onClick={() => navigate("/items/new")}
              onPointerEnter={prefetchForm}
              onFocus={prefetchForm}
            />
          </div>
        </div>
      );
    case "detail":
      return (
        <div class="px-mhead px-mhead--back">
          <Back />
          <span class="px-mhead__id">{props.id}</span>
          <HeaderSlot />
        </div>
      );
    case "form":
      return (
        <div class="px-mhead px-mhead--back">
          <Back />
          <span class="px-mhead__title">{props.title}</span>
        </div>
      );
  }
}
