import type { Params } from "../routes";

/** Stub until task 10 builds the form. */
export function FormPage({ params }: { params: Params }) {
  return <h1 tabindex={-1}>{params.id ? `Edit ${params.id}` : "New item"}</h1>;
}
