import { copyWithTip } from "./copy";
import "./link.css";

/** R2.2/R2.3: a non-asset path as a button that copies it; Enter and Space are native. */
export function PathLink({ path }: { path: string }) {
  return (
    <button
      type="button"
      class="px-link px-link--mono"
      aria-label={`Copy path ${path}`}
      onClick={(e) => copyWithTip(e.currentTarget, path)}
    >
      {path}
    </button>
  );
}
