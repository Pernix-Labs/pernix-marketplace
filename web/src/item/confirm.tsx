import { Dialog } from "../ui/Dialog";

export function Confirm({ title, onClose }: { title: string; onClose: () => void }) {
  return <Dialog title={title} onClose={onClose} />;
}
