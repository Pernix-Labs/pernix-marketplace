import { MarkdownEditor } from "../editor/MarkdownEditor";

export function Composer({
  value,
  onInput,
  item,
}: {
  value: string;
  onInput(v: string): void;
  item: string;
}) {
  return <MarkdownEditor value={value} onInput={onInput} item={item} label="Message" />;
}
