import { BottomSheet } from "./BottomSheet";
import { Dialog, type DialogSize, type ModalProps } from "./Dialog";
import { useMobile } from "./media";

export function Overlay({
  size,
  animate,
  ...props
}: ModalProps & { size?: DialogSize; animate?: boolean }) {
  return useMobile() ? (
    <BottomSheet full={size === "lg" || size === "xl"} {...props} />
  ) : (
    <Dialog size={size} animate={animate} {...props} />
  );
}
