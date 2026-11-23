import { Dialog } from "../ui/Dialog";

export function Approvals({ onClose }: { onClose: () => void }) {
  return <Dialog title="Approvals" onClose={onClose} />;
}
