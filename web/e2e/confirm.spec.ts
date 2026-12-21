import type { Page } from "@playwright/test";
import type { ItemView } from "../src/api";
import { AT, event, flag, hashOf, itemFor, ruleError, SPEC } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    expect(
      errors.filter((e) => !allowed.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});
const CONFLICT = [/status of 409 /];

const T0 = 1_795_000_000_000;
const DOCS = `/items/${SPEC}/docs?doc=design`;
const MERGE = "it_ae00000001";
const CAP = "it_ae00000002";

async function signIn(page: Page, fake: Fake, path: string) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

/** Aborts the first command POST (network failure); returns every command's Idempotency-Key. */
async function failOnce(page: Page) {
  const keys: string[] = [];
  await page.route("**/api/items/*/commands", (route) => {
    keys.push(route.request().headers()["idempotency-key"]);
    return keys.length === 1 ? route.abort("failed") : route.continue();
  });
  return keys;
}

function chunks(page: Page, names: string[]) {
  const seen: string[] = [];
  page.on("request", (r) => {
    const f = new URL(r.url()).pathname.split("/").pop() ?? "";
    if (f.endsWith(".js") && names.some((n) => f.startsWith(`${n}-`))) seen.push(f);
  });
  return seen;
}

const dialog = (page: Page) => page.getByRole("dialog", { name: /\?$/ });
const headerButton = (page: Page, name: string) =>
  page.locator(".px-ihead__actions button", { hasText: new RegExp(`^${name}$`) });
const kinds = (fake: Fake, kind: string) => fake.commands().filter((c) => c.body?.kind === kind);

const merging: ItemView = itemFor("pr", {
  id: MERGE,
  title: "Merge fixture",
  pr: {
    number: 42,
    head: "abcdef0123456789",
    ci: "pending",
    ciAt: T0,
    conflict: false,
    verdict: "pending",
    verdictAt: null,
    permission: null,
    merged: null,
    cleanupDone: false,
  },
  flags: [flag.mergePermission],
});

const capped = (status: ItemView["status"] = "code-review"): ItemView => {
  const v = itemFor(status, { id: CAP, title: "Cap fixture", flags: [flag.roundCap()] });
  return { ...v, review: { ...v.review, rejections: 3, heldSince: T0 } };
};

test.describe("Approve doc", () => {
  test("names doc and hash, sends nothing before confirm, held 200 keeps the old state", async ({
    fake,
    page,
  }) => {
    const lazy = chunks(page, ["ConfirmDialog", "confirm"]);
    await signIn(page, fake, DOCS);
    await expect(page.locator(".px-docs__body h1")).toHaveText("design.md");
    expect(lazy, "confirm chunk loads on the gesture only").toEqual([]);

    await page.getByRole("button", { name: "Approve", exact: true }).click();
    await expect(dialog(page)).toContainText("Approve Design?");
    await expect(dialog(page)).toContainText("You are approving Design version 0000000");
    expect(lazy.length).toBeGreaterThan(0);
    expect(fake.commands()).toEqual([]);

    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await dialog(page).getByRole("button", { name: "Approve Design" }).click();
    await expect(dialog(page).getByRole("button", { name: "Approving…" })).toBeDisabled();
    await expect(page.locator(".px-dochead__head")).toContainText("Pending review");
    await expect(page.locator(".px-docswitch .px-pip").nth(1)).toHaveClass(
      /px-pip--pending-review/,
    );
    release();
    await expect(dialog(page)).toHaveCount(0);
    await expect(page.locator(".px-dochead__head")).toContainText("DesignApproved");
    await expect(page.locator(".px-docswitch .px-pip").nth(1)).toHaveClass(/px-pip--approved/);

    const sent = kinds(fake, "approve-doc");
    expect(sent).toHaveLength(1);
    expect(sent[0].body).toEqual({
      kind: "approve-doc",
      doc: "design",
      hash: hashOf(AT.design),
      via: "ui",
      quote: null,
    });
    expect(sent[0].key).toBeTruthy();
  });

  test.describe(() => {
    test.use({ allowed: CONFLICT });
    test("stale doc: one request, new version shown with the banner, not approved", async ({
      fake,
      page,
    }) => {
      await signIn(page, fake, DOCS);
      await expect(page.locator(".px-docs__body h1")).toHaveText("design.md");
      await page.getByRole("button", { name: "Approve", exact: true }).click();
      await expect(dialog(page)).toContainText("version 0000000");
      // A new version lands with no doc event: only the refusal can bring it on screen.
      const a = fake.swapDoc("design");
      await dialog(page).getByRole("button", { name: "Approve Design" }).click();
      await expect(dialog(page)).toHaveCount(0);
      await expect(page.getByRole("alert")).toContainText(
        "Design changed since you read it. A newer version is shown. Review it before approving.",
      );
      await expect(page.locator(".px-docs__body h1")).toHaveText("design.md (new version)");
      await expect(page.locator(".px-dochead__head")).toContainText("DesignPending review");
      expect(kinds(fake, "approve-doc")).toHaveLength(1);
      expect(kinds(fake, "approve-doc")[0].body).toMatchObject({ hash: hashOf(AT.design) });
      expect(a.hash).not.toBe(hashOf(AT.design));
      await page.getByRole("button", { name: "Approve", exact: true }).click();
      await expect(dialog(page)).toContainText(`version ${a.hash.slice(7, 14)}`);
      await dialog(page).getByRole("button", { name: "Cancel" }).click();
      expect(kinds(fake, "approve-doc")).toHaveLength(1);
    });
  });

  test("network failure: Retry sends the same Idempotency-Key", async ({ fake, page }) => {
    const keys = await failOnce(page);
    await signIn(page, fake, DOCS);
    await page.getByRole("button", { name: "Approve", exact: true }).click();
    await dialog(page).getByRole("button", { name: "Approve Design" }).click();
    await expect(dialog(page)).toContainText("Couldn't approve. Try again.");
    await dialog(page).getByRole("button", { name: "Approve Design" }).click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(page.locator(".px-dochead__head")).toContainText("DesignApproved");
    expect(keys).toHaveLength(2);
    expect(keys[1]).toBe(keys[0]);
    expect(kinds(fake, "approve-doc").map((c) => c.key)).toEqual([keys[0]]);
  });
});

test.describe("Approve merge", () => {
  test("names item and PR, nothing before confirm, held 200 keeps the header", async ({
    fake,
    page,
  }) => {
    fake.setItem(merging);
    const lazy = chunks(page, ["confirm"]);
    await signIn(page, fake, `/items/${MERGE}`);
    await expect(headerButton(page, "Approve merge")).toBeVisible();
    expect(lazy, "confirm chunk loads on the gesture only").toEqual([]);
    await headerButton(page, "Approve merge").click();
    await expect(dialog(page)).toContainText("Approve merge?");
    await expect(dialog(page)).toContainText(
      `${MERGE} “Merge fixture”: checks are green. The foreman merges pull request #42.`,
    );
    await expect(dialog(page).getByRole("button", { name: "Cancel" })).toBeFocused();
    expect(lazy.length).toBeGreaterThan(0);
    expect(fake.commands()).toEqual([]);

    const release = fake.hold(`/api/items/${MERGE}/commands`);
    await dialog(page).getByRole("button", { name: "Approve merge" }).click();
    await expect(dialog(page).getByRole("button", { name: "Approving…" })).toBeDisabled();
    await expect(headerButton(page, "Approve merge")).toHaveCount(1);
    release();
    await expect(page.locator(".px-toasts")).toContainText("Merge approved.");
    await expect(dialog(page)).toHaveCount(0);
    await expect(headerButton(page, "Approve merge")).toHaveCount(0);
    expect(fake.commands().map((c) => c.body)).toEqual([{ kind: "grant-merge" }]);
  });

  test("network failure: Retry sends the same Idempotency-Key", async ({ fake, page }) => {
    fake.setItem(merging);
    const keys = await failOnce(page);
    await signIn(page, fake, `/items/${MERGE}`);
    await headerButton(page, "Approve merge").click();
    await dialog(page).getByRole("button", { name: "Approve merge" }).click();
    await expect(dialog(page)).toContainText("Couldn't approve the merge. Try again.");
    await dialog(page).getByRole("button", { name: "Approve merge" }).click();
    await expect(page.locator(".px-toasts")).toContainText("Merge approved.");
    expect(keys).toHaveLength(2);
    expect(keys[1]).toBe(keys[0]);
    expect(kinds(fake, "grant-merge").map((c) => c.key)).toEqual([keys[0]]);
  });
});

test.describe("Override", () => {
  test("reason required, nothing before confirm, held 200 keeps the header and banner", async ({
    fake,
    page,
  }) => {
    fake.setItem(capped());
    await signIn(page, fake, `/items/${CAP}`);
    await expect(page.getByText("Third rejection from Code Review")).toBeVisible();
    await headerButton(page, "Override").click();
    await expect(dialog(page)).toContainText("Override the round cap?");
    await expect(dialog(page)).toContainText(
      `${CAP} “Cap fixture” has 3 rejections from Code Review. Override allows one more round and moves the item back to In Progress. The reason goes to History.`,
    );
    const reason = dialog(page).getByRole("textbox", { name: "Reason" });
    const confirm = dialog(page).getByRole("button", { name: "Override" });
    await expect(reason).toBeFocused();
    await expect(confirm).toBeDisabled();
    await reason.fill("   ");
    await expect(confirm).toBeDisabled();
    // A long reason, past the field's 60dvh cap, stops where the dialog body ends: the body does not scroll.
    await page.setViewportSize({ width: page.viewportSize()?.width ?? 0, height: 600 });
    await reason.fill(Array(80).fill("line").join("\n"));
    const body = dialog(page).locator(".px-dialog__body, .px-sheet__body");
    expect(await body.evaluate((b) => b.scrollHeight - b.clientHeight)).toBe(0);
    await reason.fill("  Flaky reviewer, one more round  ");
    await expect(confirm).toBeEnabled();
    expect(fake.commands()).toEqual([]);

    const release = fake.hold(`/api/items/${CAP}/commands`);
    await confirm.click();
    await expect(dialog(page).getByRole("button", { name: "Overriding…" })).toBeDisabled();
    await expect(headerButton(page, "Override")).toHaveCount(1);
    await expect(page.getByText("Third rejection from Code Review")).toBeVisible();
    release();
    await expect(page.locator(".px-toasts")).toContainText("Round cap overridden.");
    await expect(dialog(page)).toHaveCount(0);
    await expect(headerButton(page, "Override")).toHaveCount(0);
    await expect(page.getByText("Third rejection from Code Review")).toHaveCount(0);
    expect(fake.commands().map((c) => c.body)).toEqual([
      { kind: "override", reason: "Flaky reviewer, one more round" },
    ]);
  });

  test("item outside the held stage: no move-back sentence", async ({ fake, page }) => {
    fake.setItem(capped("in-progress"));
    await signIn(page, fake, `/items/${CAP}`);
    await headerButton(page, "Override").click();
    await expect(dialog(page)).toContainText(
      `${CAP} “Cap fixture” has 3 rejections from Code Review. Override allows one more round. The reason goes to History.`,
    );
  });

  test.describe(() => {
    test.use({ allowed: CONFLICT });
    test("daemon refusal shows under the reason field", async ({ fake, page }) => {
      fake.setItem(capped());
      fake.onCommand(() => ({ status: 409, body: ruleError("nothing-held") }));
      await signIn(page, fake, `/items/${CAP}`);
      await headerButton(page, "Override").click();
      const reason = dialog(page).getByRole("textbox", { name: "Reason" });
      await reason.fill("One more");
      await dialog(page).getByRole("button", { name: "Override" }).click();
      await expect(dialog(page).locator(".px-confirm")).toContainText("Nothing is held.");
      await expect(reason).toHaveValue("One more");
      expect(kinds(fake, "override")).toHaveLength(1);
    });
  });

  test("network failure: Retry sends the same Idempotency-Key", async ({ fake, page }) => {
    fake.setItem(capped());
    const keys = await failOnce(page);
    await signIn(page, fake, `/items/${CAP}`);
    await headerButton(page, "Override").click();
    await dialog(page).getByRole("textbox", { name: "Reason" }).fill("One more");
    await dialog(page).getByRole("button", { name: "Override" }).click();
    await expect(dialog(page)).toContainText("Couldn't override. Try again.");
    await dialog(page).getByRole("button", { name: "Override" }).click();
    await expect(page.locator(".px-toasts")).toContainText("Round cap overridden.");
    expect(keys).toHaveLength(2);
    expect(keys[1]).toBe(keys[0]);
    expect(kinds(fake, "override").map((c) => c.key)).toEqual([keys[0]]);
  });

  test("the stage stays the one captured at open when the flag changes", async ({ fake, page }) => {
    const v = capped();
    fake.setItem(v);
    await signIn(page, fake, `/items/${CAP}`);
    await headerButton(page, "Override").click();
    await expect(dialog(page)).toContainText("rejections from Code Review");
    fake.setItem({
      ...v,
      flags: [flag.roundCap("qa")],
      review: { ...v.review, heldSince: null },
      qa: { ...v.qa, rejections: 2, heldSince: T0 },
    });
    fake.emit({ ...event(CAP, "review"), id: { item: CAP, key: "cap-qa", group: 0 } });
    await expect(page.getByText("Second rejection from QA")).toBeVisible();
    await expect(dialog(page)).toContainText("rejections from Code Review");
    await expect(dialog(page)).not.toContainText("from QA");
  });
});
