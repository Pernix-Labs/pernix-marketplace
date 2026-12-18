import type { AttachmentView } from "../api";
import { attachmentUrl } from "../client/attachments";
import { Overlay } from "../ui/Overlay";
import { display } from "./display";

/** DS8: full-size image overlay. Overlay's modal hook handles Escape and returns focus to the trigger (R15.4). */
export function ImageView({
  item,
  a,
  onClose,
}: {
  item: string;
  a: AttachmentView;
  onClose: () => void;
}) {
  return (
    <Overlay title={a.name} size="fit" onClose={onClose} closeOnOutside>
      {display(a) === "image" && (
        <img class="px-imgview" src={attachmentUrl(item, a.id)} alt={a.name} />
      )}
    </Overlay>
  );
}
