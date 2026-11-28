import { expect, test } from "vitest";
import { preText } from "./pre";

test("matrix and limit precondition texts (R12.1, R12.3)", () => {
  expect(preText("agent-set")).toBe("An agent from the Pernix agent matrix");
  expect(preText("model-set")).toBe("A model from the Pernix agent matrix");
  expect(preText("capacity")).toBe("A free slot under the in-progress item limit");
  expect(preText("dag-complete")).toBe("Every DAG task approved");
});
