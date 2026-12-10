import type { Page } from "@playwright/test";
import type { CommandKind, ItemView } from "../src/api";
import { itemFor } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { expect, test } from "./test";

const T0 = 1_795_000_000_000;
const ID = "it_0000000001";
const DEP = "it_0000000002";
const ITEM = `/items/${ID}`;
const EDIT = `${ITEM}/edit`;

const view = (p: Partial<ItemView> = {}): ItemView =>
  itemFor("planned", {
    id: ID,
    title: "Edit me",
    assignee: "none",
    deps: [{ target: DEP, until: "start", addedAt: T0 }],
    ...p,
  });

/** Opens the edit page from the item page, so browser back is an in-app popstate. */
async function open(page: Page, fake: Fake) {
  fake.setItem(view());
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(ITEM);
  await expect.poll(() => fake.streams()).toBe(1);
  await page.getByRole("link", { name: "Edit", exact: true }).click();
  await expect(page).toHaveURL(EDIT);
  await expect(title(page)).toHaveValue("Edit me");
}

const title = (page: Page) => page.getByLabel("Title", { exact: true });
const dialog = (page: Page) => page.getByRole("dialog", { name: "Discard changes?" });
const mobile = (page: Page) => (page.viewportSize()?.width ?? 0) < 640;

// A real click and keys give the sticky user activation Chromium needs before it shows beforeunload.
async function dirty(page: Page) {
  await title(page).click();
  await title(page).fill("");
  await title(page).pressSequentially("Typed");
}

async function discardAsked(page: Page) {
  await expect(dialog(page)).toBeVisible();
  await expect(dialog(page)).toContainText("Your changes to this item are not saved.");
  await expect(dialog(page).getByRole("button", { name: "Keep editing" })).toBeFocused();
}

const LEAVES: {
  name: string;
  only?: "desktop" | "mobile";
  to: string;
  go(p: Page): Promise<void>;
}[] = [
  {
    name: "Cancel",
    to: ITEM,
    go: (p) => p.getByRole("button", { name: "Cancel" }).click(),
  },
  {
    name: "in-app link",
    to: `/items/${DEP}`,
    go: (p) => p.getByRole("link", { name: DEP }).click(),
  },
  {
    name: "breadcrumb",
    only: "desktop",
    to: "/projects",
    go: (p) =>
      p
        .getByRole("navigation", { name: "Breadcrumb" })
        .getByRole("link", { name: "Projects" })
        .click(),
  },
  {
    name: "mobile back",
    only: "mobile",
    to: ITEM,
    go: (p) => p.getByRole("button", { name: "Back" }).click(),
  },
  { name: "browser back", to: ITEM, go: (p) => p.goBack().then(() => undefined) },
];

for (const l of LEAVES) {
  test(`dirty ${l.name}: Keep editing keeps values, Discard leaves`, async ({ fake, page }) => {
    test.skip(l.only !== undefined && (l.only === "mobile") !== mobile(page), `${l.only} only`);
    await open(page, fake);
    await dirty(page);
    await l.go(page);
    await discardAsked(page);
    await dialog(page).getByRole("button", { name: "Keep editing" }).click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(page).toHaveURL(EDIT);
    await expect(title(page)).toHaveValue("Typed");

    await l.go(page);
    await discardAsked(page);
    await dialog(page).getByRole("button", { name: "Discard" }).click();
    await expect(page).toHaveURL(l.to);
    await expect(dialog(page)).toHaveCount(0);
  });

  test(`clean ${l.name} leaves without a dialog`, async ({ fake, page }) => {
    test.skip(l.only !== undefined && (l.only === "mobile") !== mobile(page), `${l.only} only`);
    await open(page, fake);
    await l.go(page);
    await expect(page).toHaveURL(l.to);
    await expect(dialog(page)).toHaveCount(0);
  });
}

test("reload while dirty raises beforeunload, clean reload does not", async ({ fake, page }) => {
  const seen: string[] = [];
  page.on("dialog", (d) => {
    seen.push(d.type());
    void d.accept();
  });
  await open(page, fake);
  await page.reload();
  await expect(title(page)).toHaveValue("Edit me");
  expect(seen).toEqual([]);

  await dirty(page);
  await page.reload();
  await expect(title(page)).toHaveValue("Edit me");
  expect(seen).toEqual(["beforeunload"]);
});

test("no dialog after a successful Save", async ({ fake, page }) => {
  let cur = view();
  fake.onCommand((id, body) => {
    const c = body as CommandKind;
    if (c.kind === "edit-title") cur = { ...cur, title: c.title };
    fake.setItem(cur);
    return { status: 200, body: { item: id, replayed: false, events: [], itemView: cur } };
  });
  const seen: string[] = [];
  page.on("dialog", (d) => {
    seen.push(d.type());
    void d.accept();
  });
  await open(page, fake);
  await dirty(page);
  await page.getByRole("button", { name: "Save changes" }).click();
  await expect(page).toHaveURL(ITEM);
  await expect(dialog(page)).toHaveCount(0);
  await page.reload();
  expect(seen).toEqual([]);
  await expect(dialog(page)).toHaveCount(0);
});
