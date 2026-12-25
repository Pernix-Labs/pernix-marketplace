import type { Msg } from "./editSave";

/** A Details row's error (`alert`) or remote-change note (`status`), under its value or in its open editor. */
export function Message({ id, msg }: { id: string; msg: Msg }) {
  if (!msg) return null;
  const error = msg.tone === "error";
  return (
    <p
      id={id}
      class={error ? "px-edit__msg px-edit__msg--error" : "px-edit__msg"}
      role={error ? "alert" : "status"}
    >
      {msg.text}
    </p>
  );
}
