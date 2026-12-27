import { renderToString } from "preact-render-to-string";
import { expect, test } from "vitest";
import type { ActorView } from "../api";
import { whoText } from "../project/text";
import { actorText } from "../text/history";
import { Who } from "./Who";

const H = "term_0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0";
const link = `<button type="button" class="px-link px-link--mono" aria-label="Focus terminal ${H}" title="${H}">term_0b1c2d3e…</button>`;
const agent = (foreman: boolean): ActorView => ({
  agent: { handle: H, agent: "claude", model: "opus", foreman },
});

test.each([
  [actorText, "Claude · Opus", "Foreman"],
  [whoText, "Claude · Opus", "Foreman"],
])("agent, foreman, human and system", (text, name, foreman) => {
  const r = (a: ActorView) => renderToString(<Who a={a} text={text} />);
  expect(r(agent(false))).toMatch(
    new RegExp(`^${name} · <span class="px-copyable px-copyable--shown">${link}`),
  );
  expect(r(agent(true))).toMatch(
    new RegExp(`^${foreman} · <span class="px-copyable px-copyable--shown">${link}`),
  );
  expect(r("human")).toBe("you");
  expect(r("system")).toBe("system");
});

test("text not ending with the handle: the full text, then the handle link", () => {
  const r = renderToString(<Who a={agent(false)} text={() => "claude · opus"} />);
  expect(r).toMatch(
    new RegExp(`^claude · opus <span class="px-copyable px-copyable--shown">${link}`),
  );
});
