import { BottomSheet } from "./BottomSheet";
import { Dialog, type ModalProps } from "./Dialog";
import { useMobile } from "./media";

export function Overlay({ size, ...props }: ModalProps & { size?: "sm" | "md" | "lg" | "fit" }) {
  return useMobile() ? (
    <BottomSheet full={size === "lg"} {...props} />
  ) : (
    <Dialog size={size} {...props} />
  );
}
