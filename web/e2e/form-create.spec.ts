import type { Locator, Page } from "@playwright/test";
import type { CreateItem, SystemStatus } from "../src/api";
import {
  applied,
  board,
  createRefused,
  entry,
  itemFor,
  renderPayload,
  ruleError,
  system,
  systemNullProjects,
  textRefused,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of allowed) {
      expect(
        errors.some((e) => x.test(e)),
        `expected console error: ${x}`,
      ).toBe(true);
    }
    expect(
      errors.filter((e) => !allowed.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});

const refusal = (status: number) =>
  new RegExp(`^Failed to load resource: the server responded with a status of ${status} `);
const mixed = {
  ...system,
  repos: [
    { ...system.repos[0], repo: "repo-1", name: "alpha-repo", project: "pernix" },
    { ...system.repos[0], repo: "repo-2", name: "orphan-repo", project: null },
  ],
} satisfies SystemStatus;

async function ready(page: Page, fake: Fake, path = "/items/new") {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
  await expect(page.getByRole("heading", { level: 1, name: "New item" })).toBeAttached();
}

type View = ReturnType<typeof itemFor>;

function createsFromBody(fake: Fake, views = new Map<string, View>()) {
  let n = 0;
  fake.onCreate((body) => {
    const b = body as CreateItem;
    const id = `it_${(0xc0 + ++n).toString(16).padStart(10, "0")}`;
    const v = itemFor("planned", {
      id,
      type: b.type,
      title: b.title,
      description: b.description,
      project: b.project,
      repo: b.repo,
      agent: b.agent,
      model: b.model,
      effort: b.effort,
      autoApprove: b.autoApprove ?? [],
      autoMerge: b.autoMerge ?? false,
      ...(b.type === "spec" && {
        autoMergeSetting: { own: b.autoMerge ?? null, default: false },
        autoApproveSetting: { own: b.autoApprove ?? null, default: true },
      }),
      relatesTo: b.relatesTo,
    });
    views.set(id, v);
    fake.setItem(v);
    return { status: 200, body: { ...applied(id), itemView: v } };
  });
}

const creates = (fake: Fake) => fake.mutations().filter((m) => m.path === "/api/items");
const createBodies = (fake: Fake) => creates(fake).map((m) => m.body as CreateItem);

async function choose(page: Page, label: string, option: string) {
  await select(page, label).click();
  await page.getByRole("menuitemradio", { name: option, exact: true }).click();
}

async function fillRequired(page: Page, title = "Ship the form") {
  await page.getByLabel("Title", { exact: true }).fill(title);
  await choose(page, "Project", "pernix");
  await choose(page, "Repo", "pernix");
}

const select = (page: Page, label: string) =>
  page.locator(`[data-field="${label.toLowerCase()}"] button.px-select`);
const createButton = (page: Page) => page.getByRole("button", { name: "Create item" });
const banner = (page: Page) => page.locator(".px-form__banner");
const helperOf = (page: Page, field: string) =>
  page.locator(`[data-field="${field}"] .px-field__helper`).first();

async function addDep(page: Page, id: string) {
  await page.getByRole("button", { name: "Add dependency" }).click();
  await page.getByRole("option", { name: new RegExp(`^${id}\\b`) }).click();
}

async function tabTo(page: Page, target: Locator, key = "Tab") {
  for (let i = 0; i < 80; i++) {
    if (await target.evaluate((el) => el === document.activeElement)) return;
    await page.keyboard.press(key);
  }
  throw new Error(`could not reach ${target} with ${key}`);
}

test.describe("C1 repos without a project", () => {
  test("every repo null: disabled No project state, no select, no invented project", async ({
    fake,
    page,
    allowed,
  }) => {
    allowed.push(refusal(400));
    fake.setSystem(systemNullProjects());
    await ready(page, fake);
    const where = page.locator('[data-field="project"]');
    await expect(where.getByText("No project", { exact: true })).toBeVisible();
    await expect(where.locator('li[aria-disabled="true"]')).toHaveText(["pernix"]);
    await expect(
      where.getByText("This repo has no project yet. Add it to a project in Orca."),
    ).toBeVisible();
    await expect(select(page, "Project")).toHaveCount(0);
    await expect(select(page, "Repo")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Choose a project" })).toHaveCount(0);

    fake.onCreate(() => ({
      status: 400,
      body: {
        kind: "bad-request",
        detail: { "bad-request": { field: "project", reason: "Choose a project." } },
        message: "bad request",
      },
    }));
    await page.getByLabel("Title", { exact: true }).fill("No project here");
    await expect(createButton(page)).toBeEnabled();
    await createButton(page).click();
    await expect(where.getByText("Choose a project.")).toBeVisible();
    const bodies = createBodies(fake);
    expect(bodies).toHaveLength(1);
    expect(bodies.every((b) => b.project === "" && b.repo === "")).toBe(true);
  });

  test("mixed system: null-project repos listed disabled under No project", async ({
    fake,
    page,
  }) => {
    fake.setSystem(mixed);
    await ready(page, fake);
    for (const label of ["Project", "Repo"]) {
      if (label === "Repo") await choose(page, "Project", "pernix");
      await select(page, label).click();
      const menu = page.getByRole("menu", { name: label });
      const group = menu.getByRole("group", { name: "No project" });
      const row = group.getByRole("menuitemradio");
      await expect(row).toHaveCount(1);
      await expect(row).toHaveAccessibleName(
        "orphan-repo This repo has no project yet. Add it to a project in Orca.",
      );
      await expect(row).toHaveAttribute("aria-disabled", "true");
      await row.click({ force: true });
      await expect(select(page, label)).not.toContainText("orphan-repo");
      await page.keyboard.press("Escape");
      await expect(menu).toHaveCount(0);
    }
    await page.getByLabel("Title", { exact: true }).fill("Mixed");
    await choose(page, "Repo", "alpha-repo");
    createsFromBody(fake);
    await createButton(page).click();
    await expect(page).toHaveURL(/\/items\/it_[0-9a-f]{10}$/);
    expect(createBodies(fake).map((b) => [b.project, b.repo])).toEqual([["pernix", "repo-1"]]);
  });
});

test.describe("C2 preview", () => {
  test("render payload stays inert", async ({ fake, page, allowed }) => {
    // The blocked onerror handler is the one expected violation (event and browser report).
    allowed.push(/^CSP violation: script-src-attr|inline event handler violates/);
    fake.onRender(() => ({ status: 200, body: { html: renderPayload } }));
    await ready(page, fake);
    await page.getByLabel("Description", { exact: true }).fill("anything");
    await page.getByRole("button", { name: "Preview" }).click();
    const preview = page.locator(".px-ed__preview .px-md");
    await expect(preview.locator("img")).toBeAttached();
    await expect.poll(() => page.evaluate(() => "__px" in window)).toBe(false);
    expect(await page.evaluate(() => (window as { __px?: number }).__px)).toBeUndefined();
  });
});

test.describe("create with deps and skips is one request; refusal creates nothing", () => {
  async function fillWithDepAndSkip(page: Page) {
    await fillRequired(page);
    await addDep(page, "item-2");
    await page.getByText("Skip PR", { exact: true }).click();
    await expect(page.getByRole("checkbox", { name: "Skip PR" })).toBeChecked();
    await page.getByLabel("Reason", { exact: true }).fill("Local only");
  }
  const ONE_REQUEST = {
    deps: [{ target: "item-2", until: "start" }],
    skips: ["pr"],
    skipsReason: "Local only",
  };

  test("one POST carries deps, skips and skipsReason; no command follows", async ({
    fake,
    page,
  }) => {
    createsFromBody(fake);
    await ready(page, fake);
    await fillWithDepAndSkip(page);
    await createButton(page).click();
    await expect(page).toHaveURL(/\/items\/it_[0-9a-f]{10}$/);
    expect(createBodies(fake)).toEqual([expect.objectContaining(ONE_REQUEST)]);
    expect(fake.mutations()).toHaveLength(1);
  });

  test("no deps or skips: body has none of the keys", async ({ fake, page }) => {
    createsFromBody(fake);
    await ready(page, fake);
    await fillRequired(page);
    await createButton(page).click();
    await expect(page).toHaveURL(/\/items\/it_[0-9a-f]{10}$/);
    const [b] = createBodies(fake);
    for (const k of ["deps", "skips", "skipsReason"]) expect(b).not.toHaveProperty(k);
  });

  test("dependency refusal shows on its row, nothing created, page stays on create", async ({
    fake,
    page,
    allowed,
  }) => {
    allowed.push(refusal(409));
    fake.onCreate(() => ({
      status: 409,
      body: ruleError({
        "dependency-cycle": { path: ["it_00000000c1", "item-2", "it_00000000c1"] },
      }),
    }));
    await ready(page, fake);
    await fillWithDepAndSkip(page);
    await createButton(page).click();
    await expect(page.locator('[data-dep="item-2"]')).toContainText(
      "item-2 already waits on this item. That would be a cycle.",
    );
    await expect(banner(page).locator(".px-banner__title")).toHaveText("1 field needs a fix");
    await expect(banner(page).locator(".px-banner__body")).toContainText("Nothing was created.");
    await expect(page).toHaveURL(/\/items\/new$/);
    expect(fake.mutations()).toHaveLength(1);
  });

  test("skip reason refusal shows at Reason, nothing created", async ({ fake, page, allowed }) => {
    allowed.push(refusal(409));
    fake.onCreate(() => ({ status: 409, body: textRefused("reason", "too-short", 1) }));
    await ready(page, fake);
    await fillWithDepAndSkip(page);
    await createButton(page).click();
    await expect(page.getByLabel("Reason", { exact: true })).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    await expect(helperOf(page, "reason")).not.toBeEmpty();
    await expect(banner(page).locator(".px-banner__title")).toHaveText("1 field needs a fix");
    await expect(banner(page).locator(".px-banner__body")).toContainText("Nothing was created.");
    await expect(page).toHaveURL(/\/items\/new$/);
    expect(fake.mutations()).toHaveLength(1);
  });

  test("destroyed create, Retry reuses key and body, replayed Applied is success", async ({
    fake,
    page,
  }) => {
    // The daemon applied the first attempt but the answer was lost; the retry replays it.
    // Chrome resends a POST once on a dropped socket, so drop until the banner shows.
    const id = "it_00000000ab";
    let dropping = true;
    fake.onCreate((body) => {
      if (dropping) return "destroy";
      const v = itemFor("planned", { id, title: (body as CreateItem).title });
      fake.setItem(v);
      return { status: 200, body: { ...applied(id), replayed: true, itemView: v } };
    });
    await ready(page, fake);
    await fillWithDepAndSkip(page);
    await createButton(page).click();
    await expect(banner(page).locator(".px-banner__title")).toHaveText(
      "Couldn't create the item. Nothing was created.",
    );
    await expect(page).toHaveURL(/\/items\/new$/);
    dropping = false;
    await banner(page).getByRole("button", { name: "Retry" }).click();
    await expect(page).toHaveURL(new RegExp(`/items/${id}$`));
    const log = fake.mutations();
    expect(log.every((m) => m.path === "/api/items")).toBe(true);
    expect(new Set(log.map((m) => m.key)).size).toBe(1);
    expect(new Set(log.map((m) => JSON.stringify(m.body))).size).toBe(1);
    expect(log[0].body).toMatchObject(ONE_REQUEST);
  });
});

test.describe("07 states", () => {
  test("Create Task", async ({ fake, page, isMobile }) => {
    createsFromBody(fake);
    await ready(page, fake);
    if (!isMobile)
      await expect(
        page.locator(".px-breadcrumb, nav[aria-label='Breadcrumb']").first(),
      ).toContainText("New item");
    await expect(page.getByRole("radio", { name: "Task" })).toBeChecked();
    await expect(
      page.getByText("Spec items get Requirements, Design, Test cases and Tasks to approve."),
    ).toBeVisible();
    for (const h of ["Where", "Who works on it", "Dependencies", "Stages"])
      await expect(page.getByRole("heading", { level: 2, name: h })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Approvals" })).toBeVisible();
    await expect(
      page
        .getByRole("radiogroup", { name: "Auto Approve" })
        .getByRole("radio", { name: "Use default (currently On)" }),
    ).toBeChecked();
    await expect(
      page
        .getByRole("radiogroup", { name: "Auto Merge" })
        .getByRole("radio", { name: "Use default (currently Off)" }),
    ).toBeChecked();
    for (const s of ["Skip Code Review", "Skip PR"])
      await expect(page.getByRole("checkbox", { name: s })).not.toBeChecked();
    // A Task's QA stage follows its QA declaration, not a skip box (P119 R4.4).
    await expect(page.getByRole("checkbox", { name: "Skip QA" })).toHaveCount(0);
    await expect(
      page.getByText("Spikes skip all three and go from In Progress to Done."),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
    await fillRequired(page);
    await createButton(page).click();
    await expect(page).toHaveURL(/\/items\/it_/);
    const [b] = createBodies(fake);
    expect(b).toMatchObject({
      type: "task",
      status: "planned",
      autoApprove: null,
      quote: null,
      relatesTo: [],
    });
    expect(b).not.toHaveProperty("autoMerge");
  });

  for (const dark of [false, true]) {
    test(`Create Spec${dark ? " · Dark" : ""}`, async ({ fake, page }) => {
      if (dark) await page.addInitScript(() => localStorage.setItem("pernix.theme", "dark"));
      createsFromBody(fake);
      await ready(page, fake);
      if (dark) await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
      await page.getByText("Spec", { exact: true }).click();
      await expect(page.getByRole("radio", { name: "Spec" })).toBeChecked();
      await expect(page.getByRole("heading", { level: 2, name: "Approvals" })).toBeVisible();
      await expect(page.getByText("Only you change these")).toBeVisible();
      const approve = page.getByRole("radiogroup", { name: "Auto Approve" });
      await expect(
        approve.getByRole("radio", { name: "Use default (currently On)" }),
      ).toBeChecked();
      await expect(
        approve.getByText("Follows the Auto Approve default on the System page."),
      ).toBeVisible();
      const merge = page.getByRole("radiogroup", { name: "Auto Merge" });
      await expect(merge.getByRole("radio", { name: "Use default (currently Off)" })).toBeChecked();
      await expect(
        merge.getByText("Follows the Auto Merge default on the System page."),
      ).toBeVisible();
      await fillRequired(page);
      await createButton(page).click();
      await expect(page).toHaveURL(/\/items\/it_/);
      const [b] = createBodies(fake);
      expect(b).toMatchObject({ type: "spec", autoApprove: null });
      expect(b).not.toHaveProperty("autoMerge");
    });
  }

  test("Create Spec: Auto Approve Use default stores unset", async ({ fake, page }) => {
    createsFromBody(fake);
    await ready(page, fake);
    await page.getByText("Spec", { exact: true }).click();
    await fillRequired(page);
    await createButton(page).click();
    await expect(page).toHaveURL(/\/items\/it_/);
    expect(createBodies(fake)[0]).toMatchObject({ type: "spec", autoApprove: null });
    await expect(
      page
        .locator(".px-kv")
        .filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) })
        .getByRole("button"),
    ).toHaveText("Use default (currently On)");
  });

  test("Create Spec: Choose documents starts from the default and sends the chosen set", async ({
    fake,
    page,
  }) => {
    createsFromBody(fake);
    await ready(page, fake);
    await page.getByText("Spec", { exact: true }).click();
    const group = page.getByRole("radiogroup", { name: "Auto Approve" });
    await group.getByText("Choose documents", { exact: true }).click();
    const docs = page.locator('[data-field="autoApprove"]');
    await expect(docs.locator(".px-token")).toHaveText([
      "Requirements",
      "Design",
      "Test cases",
      "Tasks",
    ]);
    await expect(docs.getByText("The foreman approves the chosen documents.")).toBeVisible();
    await docs.locator("button.px-select").click();
    await page.getByRole("menuitemcheckbox", { name: "Design" }).click();
    await page.keyboard.press("Escape");
    await expect(docs.locator(".px-token")).toHaveText(["Requirements", "Test cases", "Tasks"]);
    await fillRequired(page);
    await createButton(page).click();
    await expect(page).toHaveURL(/\/items\/it_/);
    expect(createBodies(fake)[0]).toMatchObject({
      type: "spec",
      autoApprove: ["requirements", "test-cases", "tasks"],
    });
  });

  test.describe(() => {
    test.use({ allowed: [refusal(404)] });
    test("older daemon (auto-approve settings 404): no Use default, all four sent", async ({
      fake,
      page,
    }) => {
      fake.onAutoApproveDefault(() => ({ status: 404 }));
      createsFromBody(fake);
      await ready(page, fake);
      await page.getByText("Spec", { exact: true }).click();
      await expect(page.getByRole("radiogroup", { name: "Auto Approve" })).toHaveCount(0);
      const docs = page.locator('[data-field="autoApprove"]');
      await expect(docs.locator(".px-token")).toHaveText([
        "Requirements",
        "Design",
        "Test cases",
        "Tasks",
      ]);
      await fillRequired(page);
      await createButton(page).click();
      await expect(page).toHaveURL(/\/items\/it_/);
      expect(createBodies(fake)[0]).toMatchObject({
        type: "spec",
        autoApprove: ["requirements", "design", "test-cases", "tasks"],
      });
    });
  });

  test.describe(() => {
    test.use({ allowed: [refusal(503)] });
    test("Create Spec with Auto Merge On sends it; failed default read says Use default", async ({
      fake,
      page,
    }) => {
      fake.onAutoMergeDefault(() => ({ status: 503 }));
      createsFromBody(fake);
      await ready(page, fake);
      await page.getByText("Spec", { exact: true }).click();
      const merge = page.getByRole("radiogroup", { name: "Auto Merge" });
      await expect(merge.getByRole("radio", { name: "Use default", exact: true })).toBeChecked();
      await merge.getByRole("radio", { name: "On", exact: true }).check();
      await expect(
        merge.getByText("The foreman merges once CI is green and QA passed."),
      ).toBeVisible();
      await fillRequired(page);
      await createButton(page).click();
      await expect(page).toHaveURL(/\/items\/it_/);
      expect(createBodies(fake)[0]).toMatchObject({ type: "spec", autoMerge: true });
    });
  });

  test.describe(() => {
    test.use({ allowed: [refusal(404)] });
    test("older daemon (settings 404): Spec offers no Use default, starts Off and sends it (G6)", async ({
      fake,
      page,
    }) => {
      fake.onAutoMergeDefault(() => ({ status: 404 }));
      createsFromBody(fake);
      await ready(page, fake);
      await page.getByText("Spec", { exact: true }).click();
      const merge = page.getByRole("radiogroup", { name: "Auto Merge" });
      await expect(merge.getByRole("radio", { name: "Off", exact: true })).toBeChecked();
      await expect(merge.getByRole("radio", { name: /Use default/ })).toHaveCount(0);
      await fillRequired(page);
      await createButton(page).click();
      await expect(page).toHaveURL(/\/items\/it_/);
      expect(createBodies(fake)[0]).toMatchObject({ type: "spec", autoMerge: false });
    });
  });

  test("Description · preview", async ({ fake, page }) => {
    const renders: unknown[] = [];
    fake.onRender((body) => {
      renders.push(body);
      return { status: 200, body: { html: "<p><strong>bold</strong> text</p>" } };
    });
    await ready(page, fake);
    await page.getByRole("button", { name: "Preview" }).click();
    await expect(page.getByText("Nothing to preview.")).toBeVisible();
    await page.getByRole("button", { name: "Write" }).click();
    await page.getByLabel("Description", { exact: true }).fill("**bold** text");
    await page.getByRole("button", { name: "Preview" }).click();
    await expect(page.getByRole("button", { name: "Preview" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await expect(page.locator(".px-ed__preview strong")).toHaveText("bold");
    expect(renders).toContainEqual({ markdown: "**bold** text", item: null });
    await page.getByRole("button", { name: "Write" }).click();
    await expect(page.getByLabel("Description", { exact: true })).toHaveValue("**bold** text");
  });

  test("Validation errors", async ({ fake, page, allowed }) => {
    allowed.push(refusal(409));
    fake.onCreate(() => ({ status: 409, body: createRefused(["title-valid", "model-set"]) }));
    await ready(page, fake);
    await choose(page, "Project", "pernix");
    await choose(page, "Repo", "pernix");
    const title = page.getByLabel("Title", { exact: true });
    for (const t of ["", "   "]) {
      await title.fill(t);
      await createButton(page).click();
      await expect(banner(page)).toBeFocused();
      await expect(banner(page).locator(".px-banner__title")).toHaveText("2 fields need a fix");
      await expect(banner(page).locator(".px-banner__body")).toContainText("Nothing was created.");
      await expect(helperOf(page, "title")).toHaveText(
        "A title is required. Up to 120 characters.",
      );
      await expect(title).toHaveAttribute("aria-invalid", "true");
      await expect(helperOf(page, "model")).toHaveText("Choose a model.");
    }
    expect(createBodies(fake).map((b) => b.title)).toEqual(["", "   "]);

    fake.onCreate(() => ({ status: 409, body: textRefused("title", "too-long", 120) }));
    await title.fill("x".repeat(121));
    await createButton(page).click();
    await expect(helperOf(page, "title")).toHaveText("Title allows at most 120 characters.");
    await expect(banner(page).locator(".px-banner__title")).toHaveText("1 field needs a fix");
    await expect(helperOf(page, "model")).not.toHaveText("Choose a model.");
    await expect(page).toHaveURL(/\/items\/new$/);
  });
});

test("prefill from the board filter", async ({ fake, page }) => {
  fake.setSystem(mixed);
  await page.addInitScript(() =>
    localStorage.setItem(
      "pernix.board.filters",
      JSON.stringify({
        v: 1,
        projects: ["pernix"],
        repos: ["repo-1"],
        mine: false,
        types: [],
        flags: [],
        text: "",
      }),
    ),
  );
  createsFromBody(fake);
  await ready(page, fake);
  await expect(select(page, "Project")).toHaveText("pernix");
  await expect(select(page, "Repo")).toHaveText("alpha-repo");
  await page.getByLabel("Title", { exact: true }).fill("Prefilled");
  await createButton(page).click();
  await expect(page).toHaveURL(/\/items\/it_/);
  expect(createBodies(fake)[0]).toMatchObject({ project: "pernix", repo: "repo-1" });
});

test("follow-up from the Done banner sends relatesTo", async ({ fake, page }) => {
  const done = "it_00000000d1";
  fake.setBoard({ ...board, entries: [{ ...entry(1), id: done, status: "done" }] });
  fake.setItem(itemFor("done", { id: done, title: "Finished work" }));
  createsFromBody(fake);
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${done}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await page.getByRole("link", { name: "New follow-up" }).click();
  await expect(page).toHaveURL(new RegExp(`/items/new\\?from=${done}$`));
  await expect(page.getByRole("link", { name: `Follow-up of ${done}` })).toBeVisible();
  await expect(select(page, "Project")).toHaveText("pernix");
  await page.getByLabel("Title", { exact: true }).fill("Follow it up");
  await createButton(page).click();
  await expect(page).toHaveURL(/\/items\/it_/);
  expect(createBodies(fake)[0]).toMatchObject({ relatesTo: [done], repo: "repo-1" });
});

test("Cancel on a follow-up goes back to the item", async ({ fake, page }) => {
  const done = "it_00000000d1";
  fake.setBoard({ ...board, entries: [{ ...entry(1), id: done, status: "done" }] });
  fake.setItem(itemFor("done", { id: done, title: "Finished work" }));
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/${done}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await page.getByRole("link", { name: "New follow-up" }).click();
  await expect(page).toHaveURL(new RegExp(`/items/new\\?from=${done}$`));
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page).toHaveURL(new RegExp(`/items/${done}$`));
});

test("Cancel on a direct load goes to the board", async ({ fake, page }) => {
  await ready(page, fake);
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page).toHaveURL(/\/board$/);
});

test("cold load of a follow-up prefills from the followed item, not the filter", async ({
  fake,
  page,
}) => {
  const done = "it_00000000d1";
  fake.setSystem(mixed);
  fake.setBoard({
    ...board,
    entries: [{ ...entry(1), id: done, status: "done", project: "pernix", repo: "repo-1" }],
  });
  await page.addInitScript(() =>
    localStorage.setItem(
      "pernix.board.filters",
      JSON.stringify({
        v: 1,
        projects: ["other"],
        repos: [],
        mine: false,
        types: [],
        flags: [],
        text: "",
      }),
    ),
  );
  const release = fake.hold("/api/board");
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(`/items/new?from=${done}`);
  await expect(page.getByRole("heading", { level: 1, name: "New item" })).toBeAttached();
  release();
  await expect(select(page, "Project")).toHaveText("pernix");
  await expect(select(page, "Repo")).toHaveText("alpha-repo");
});

test("description editor is 07 Md 120 / Touch 176 in Write and Preview", async ({
  fake,
  page,
  isMobile,
}) => {
  await ready(page, fake);
  const h = isMobile ? 176 : 120;
  const body = page.locator(".px-ed__body");
  expect((await body.boundingBox())?.height).toBe(h);
  await page.getByRole("button", { name: "Preview" }).click();
  expect((await body.boundingBox())?.height).toBe(h);
});

test("success opens the item page", async ({ fake, page }) => {
  createsFromBody(fake);
  await ready(page, fake);
  await fillRequired(page, "Lands on the item");
  await createButton(page).click();
  await expect(page).toHaveURL(/\/items\/it_[0-9a-f]{10}$/);
  await expect(page.getByRole("heading", { level: 1 })).toContainText("Lands on the item");
  expect(creates(fake)).toHaveLength(1);
  expect(creates(fake)[0].key).toBeTruthy();
});

test("create network failure, Retry sends one create with the same key", async ({ fake, page }) => {
  // Chrome resends a POST once on a dropped socket, so drop until the banner shows.
  let dropping = true;
  fake.onCreate((body) => {
    if (dropping) return "destroy";
    const id = "it_00000000aa";
    const v = itemFor("planned", { id, title: (body as CreateItem).title });
    fake.setItem(v);
    return { status: 200, body: { ...applied(id), itemView: v } };
  });
  await ready(page, fake);
  await fillRequired(page);
  await createButton(page).click();
  await expect(banner(page).locator(".px-banner__title")).toHaveText(
    "Couldn't create the item. Nothing was created.",
  );
  await expect(page).toHaveURL(/\/items\/new$/);
  const failed = creates(fake).length;
  dropping = false;
  await banner(page).getByRole("button", { name: "Retry" }).click();
  await expect(page).toHaveURL(/\/items\/it_00000000aa$/);
  const log = creates(fake);
  expect(log).toHaveLength(failed + 1);
  expect(new Set(log.map((m) => m.key)).size).toBe(1);
  expect(new Set(log.map((m) => JSON.stringify(m.body))).size).toBe(1);
});

test("offline disables Create with Reconnect to save.", async ({ fake, page }) => {
  await ready(page, fake);
  await fillRequired(page);
  fake.down(true);
  await expect(createButton(page)).toBeDisabled();
  await expect(page.getByText("Reconnect to save.")).toBeVisible();
  const title = page.getByLabel("Title", { exact: true });
  await title.fill("Still editable");
  await expect(title).toHaveValue("Still editable");
  expect(creates(fake)).toHaveLength(0);
});

test("a menu choice keeps focus where Tab moved it next", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "keyboard flow");
  await ready(page, fake);
  await tabTo(page, select(page, "Project"));
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitemradio", { name: "pernix", exact: true })).toBeFocused();
  // Frozen timers hold every deferred effect, so a late focus restore would land after the Tab.
  await page.clock.install();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.clock.runFor(1000);
  await expect(select(page, "Repo")).toBeFocused();
});

test("keyboard-only create", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "keyboard-only create is a desktop flow");
  createsFromBody(fake);
  await ready(page, fake);
  await tabTo(page, page.getByLabel("Title", { exact: true }));
  await page.keyboard.type("Typed only");
  for (const label of ["Project", "Repo"]) {
    await tabTo(page, select(page, label));
    await page.keyboard.press("Enter");
    const item = page.getByRole("menuitemradio", { name: "pernix", exact: true });
    await expect(item).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(select(page, label)).toHaveText("pernix");
  }
  await tabTo(page, createButton(page), "Shift+Tab");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/items\/it_/);
  expect(createBodies(fake)[0]).toMatchObject({
    title: "Typed only",
    project: "pernix",
    repo: "repo-1",
  });
});
