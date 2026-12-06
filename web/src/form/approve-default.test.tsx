import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import { board, system } from "../../e2e/fake/fixtures";
import { EMPTY } from "../board/filters";
import type { FormValues } from "./state";

// Effects run during render; a default not read yet (`null`) reads as an older daemon's 404 (`undefined`).
vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  return {
    ...real,
    useState: (init: unknown) => [init === null ? undefined : init, () => {}],
    useEffect: (fn: () => void) => fn(),
  };
});
vi.mock("../client/settings", () => ({
  autoApproveDefault: () => new Promise(() => {}),
  autoMergeDefault: () => new Promise(() => {}),
}));

const { SidePanels } = await import("./SidePanels");
const { approveOf, defaults } = await import("./state");

const render = (values: FormValues, set: (p: Partial<FormValues>) => void) =>
  renderToString(
    <SidePanels
      values={values}
      set={set}
      field={(_k, helper) => ({ readOnly: false, helper })}
      mobile={false}
      system={system}
      board={board}
      view={null}
      baseSkips={[]}
      depErrors={{}}
    />,
  );

test("unknown Auto Approve default: a new Task form switched to Spec selects all four docs", () => {
  let v: FormValues = { ...defaults(EMPTY, null, null, system), type: "task" };
  expect(v.autoApprove).toBeNull();
  render(v, (p) => {
    v = { ...v, ...p };
  });
  expect(approveOf(v)).toEqual(["test-cases"]);
  v = { ...v, type: "spec" };
  const all = ["requirements", "design", "test-cases", "tasks"];
  expect(approveOf(v)).toEqual(all);
  const html = render(v, () => {});
  for (const label of ["Requirements", "Design", "Test cases", "Tasks"])
    expect(html).toContain(`>${label}<`);
});
