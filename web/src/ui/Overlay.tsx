import { BottomSheet } from "./BottomSheet";
import { Dialog, type ModalProps } from "./Dialog";
import { useMobile } from "./media";

export function Overlay({ size, ...props }: ModalProps & { size?: "sm" | "md" }) {
  return useMobile() ? <BottomSheet {...props} /> : <Dialog size={size} {...props} />;
}
