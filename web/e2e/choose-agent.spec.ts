import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { itemFor, movesFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const ID = "it_0000000001";
const ITEM = `/items/${ID}`;
const EDIT = `${ITEM}/edit`;
const ANOTHER = "another login's board";

const draft = (p: Partial<ItemView> = {}): ItemView =>
  itemFor("draft", {
    id: ID,
    title: "Choose me",
    agent: null,
    model: null,
    effort: null,
    assignee: "none",
    flags: [{ kind: "waiting-human", reason: "proposal", raisedAt: 1_795_000_000_000 }],
    moves: movesFor("draft", "preconditions"),
    ...p,
  });

async function ready(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

function boxes(page: Page) {
  return page.evaluate(() => {
    const box = (sel: string) => {
      const r = document.querySelector(sel)?.getBoundingClientRect();
      return r ? { top: Math.round(r.top), bottom: Math.round(r.bottom) } : null;
    };
    const bar = box(".px-form__footer");
    return {
      vh: innerHeight,
      agent: box('[data-field="agent"]'),
      model: box('[data-field="model"]'),
      bar: bar ?? { top: innerHeight, bottom: innerHeight },
    };
  });
}

test("Choose agent: the Agent control has focus and sits above the Save bar", async ({
  fake,
  page,
}) => {
  fake.setItem(draft());
  await ready(page, fake, ITEM);
  await page.getByRole("link", { name: "Choose agent" }).click();
  await expect(page).toHaveURL(`${fake.url}${EDIT}#agent`);
  await expect(page.getByRole("heading", { level: 1, name: `Edit ${ID}` })).toBeVisible();
  await expect(page.locator('[data-field="agent"] .px-select')).toBeFocused();
  await expect
    .poll(async () => {
      const b = await boxes(page);
      return b.agent !== null && b.agent.top >= 0 && b.agent.bottom <= b.bar.top;
    })
    .toBe(true);
  const b = await boxes(page);
  expect(b.agent?.bottom ?? Number.POSITIVE_INFINITY).toBeLessThanOrEqual(b.vh);
  expect(b.model?.top ?? -1).toBeGreaterThanOrEqual(0);
  expect(b.model?.bottom ?? Number.POSITIVE_INFINITY).toBeLessThanOrEqual(b.bar.top);
});

test("plain Edit opens the form with the heading focused and no field focused", async ({
  fake,
  page,
}) => {
  fake.setItem(draft());
  await ready(page, fake, ITEM);
  await page.getByRole("link", { name: "Edit", exact: true }).click();
  await expect(page).toHaveURL(`${fake.url}${EDIT}`);
  await expect(page.getByRole("heading", { level: 1, name: `Edit ${ID}` })).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(0);
});

test("Choose agent survives reload: the field is focused again", async ({ fake, page }) => {
  fake.setItem(draft());
  await ready(page, fake, `${EDIT}#agent`);
  await expect(page.locator('[data-field="agent"] .px-select')).toBeFocused();
});

test("Choose agent, then Back, then Choose agent again: the field is focused again", async ({
  fake,
  page,
}) => {
  fake.setItem(draft());
  await ready(page, fake, ITEM);
  await page.getByRole("link", { name: "Choose agent" }).click();
  await expect(page.locator('[data-field="agent"] .px-select')).toBeFocused();
  await page.goBack();
  await expect(page.getByRole("link", { name: "Choose agent" })).toBeVisible();
  await page.getByRole("link", { name: "Choose agent" }).click();
  await expect(page.locator('[data-field="agent"] .px-select')).toBeFocused();
});

test("closed item of this login: no another-login text", async ({ fake, page }) => {
  fake.setItem(
    itemFor("abandoned", {
      id: ID,
      title: "Closed here",
      writable: false,
      login: "octo",
      assignee: "none",
    }),
  );
  await ready(page, fake, ITEM);
  await expect(page.getByRole("heading", { level: 1, name: "Closed here" })).toBeVisible();
  await expect(page.getByText(ANOTHER)).toHaveCount(0);
});

test("open item of another login: the another-login text stays", async ({ fake, page }) => {
  fake.setItem(
    itemFor("planned", {
      id: ID,
      title: "Theirs",
      writable: false,
      login: "someone-else",
      assignee: "none",
    }),
  );
  await ready(page, fake, ITEM);
  await expect(page.getByRole("heading", { level: 1, name: "Theirs" })).toBeVisible();
  await expect(page.getByText(ANOTHER).first()).toBeVisible();
});

test("a late agent list does not take focus from a field the user is typing in", async ({
  fake,
  page,
}) => {
  fake.setItem(draft());
  const release = fake.hold("/api/agents");
  await ready(page, fake, `${EDIT}#agent`);
  const title = page.getByLabel("Title", { exact: true });
  await title.click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("one");
  await expect(title).toHaveValue("one");
  const scrollBefore = await page.evaluate(() => scrollY);
  release();
  await expect(page.locator('[data-field="agent"] button.px-select')).toBeVisible();
  await expect(title).toBeFocused();
  await page.keyboard.type(" two");
  await expect(title).toHaveValue("one two");
  await expect(title).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(scrollBefore);
});
