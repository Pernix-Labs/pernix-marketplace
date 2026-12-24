import type { Page } from "@playwright/test";
import type { CommandKind, ItemView } from "../src/api";
import { advance, settled } from "./clock";
import { event, itemFor, ruleError } from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { agentPicker } from "./picker";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: string[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of allowed) {
      const i = errors.indexOf(x);
      expect(i, `expected console error: ${x}`).toBeGreaterThanOrEqual(0);
      errors.splice(i, 1);
    }
    expect(errors, "console errors, page errors or CSP violations").toEqual([]);
  },
});

const T0 = 1_795_000_000_000;
const ID = "it_0000000001";
const DEP = "it_0000000002";
const EDIT = `/items/${ID}/edit`;
const CONFLICT = "Failed to load resource: the server responded with a status of 409 (Conflict)";

const base = (p: Partial<ItemView> = {}): ItemView =>
  itemFor("planned", {
    id: ID,
    title: "Edit me",
    agent: "claude",
    model: "opus",
    effort: null,
    assignee: "none",
    ...p,
  });

async function ready(page: Page, fake: Fake, path = EDIT) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
  await expect.poll(() => fake.streams()).toBe(1);
}

/** The engine's view after `c`; only the commands the form sends. */
function apply(v: ItemView, c: CommandKind): ItemView {
  switch (c.kind) {
    case "edit-title":
      return { ...v, title: c.title };
    case "edit-description":
      return { ...v, description: c.description };
    case "edit-agent-model":
      return { ...v, agent: c.agent, model: c.model };
    case "edit-effort":
      return { ...v, effort: c.effort };
    case "remove-dependency":
      return { ...v, deps: v.deps.filter((d) => d.target !== c.target) };
    case "add-dependency":
      return { ...v, deps: [...v.deps, { target: c.target, until: c.until, addedAt: T0 }] };
    case "edit-type":
      // New daemon: edit-type keeps the own Auto Merge value (R9.5).
      return {
        ...v,
        type: c.type,
        autoMergeSetting: v.autoMergeSetting ?? { own: v.autoMerge, default: false },
      };
    case "set-auto-merge":
      return { ...v, autoMerge: c.on ?? false, autoMergeSetting: { own: c.on, default: false } };
    default:
      return v;
  }
}

/** Commands apply to the stored view; `refuse` may drop the socket or refuse one first. */
function engine(fake: Fake, v: ItemView, refuse?: (c: CommandKind) => "destroy" | object | null) {
  let cur = v;
  fake.setItem(cur);
  fake.onCommand((id, body) => {
    const c = body as CommandKind;
    const r = refuse?.(c);
    if (r === "destroy") return "destroy";
    if (r) return { status: 409, body: r };
    cur = apply(cur, c);
    fake.setItem(cur);
    return { status: 200, body: { item: id, replayed: false, events: [], itemView: cur } };
  });
  return (p: Partial<ItemView>) => {
    cur = { ...cur, ...p };
    fake.setItem(cur);
  };
}

const commands = (fake: Fake) =>
  fake
    .mutations()
    .filter((m) => m.path === `/api/items/${ID}/commands`)
    .map((m) => ({ kind: (m.body as CommandKind).kind, key: m.key, body: m.body }));
const gets = (fake: Fake) => fake.requests.filter((r) => r === `GET /api/items/${ID}`).length;
const save = (page: Page) => page.getByRole("button", { name: "Save changes" });
const banner = (page: Page) => page.locator(".px-form__banner");
const field = (page: Page, label: string) => page.getByLabel(label, { exact: true });

const live = (fake: Fake, key: string) =>
  fake.emit({ ...event(ID), id: { item: ID, key, group: 0 } });

async function pick(page: Page, label: string, option: string) {
  await agentPicker(page, label).click();
  await page.getByRole("menuitemradio", { name: option, exact: true }).click();
}

test("C3: dropped edit-agent-model, Retry resends only it with its key", async ({ fake, page }) => {
  let dropped = false;
  engine(fake, base(), (c) => {
    if (c.kind !== "edit-agent-model" || dropped) return null;
    dropped = true;
    return "destroy";
  });
  // Chromium silently retries a POST once when a reused keep-alive socket drops, hiding the failure.
  await page.route(`**/api/items/${ID}/commands`, async (r) => {
    try {
      await r.fulfill({ response: await r.fetch() });
    } catch {
      await r.abort("connectionreset");
    }
  });
  await ready(page, fake);
  await field(page, "Title").fill("New title");
  await pick(page, "Agent", "Codex");
  await pick(page, "Model", "GPT-5");
  await pick(page, "Effort", "high");
  await save(page).click();

  await expect(banner(page)).toContainText("Couldn't save.");
  await expect(banner(page)).toContainText("Saved: Title. Not saved: Agent and model, Effort.");
  await expect(page).toHaveURL(EDIT);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  await expect(banner(page)).toHaveCount(0);

  const log = commands(fake);
  expect(log.map((c) => c.kind)).toEqual([
    "edit-title",
    "edit-agent-model",
    "edit-agent-model",
    "edit-effort",
  ]);
  expect(log[1].key).not.toBeNull();
  expect(log[2].key).toBe(log[1].key);
  expect(log[2].body).toEqual(log[1].body);
  expect(new Set(log.map((c) => c.key)).size).toBe(3);
});

test("Save success paints the saved view, then reads once in the background", async ({
  fake,
  page,
}) => {
  engine(fake, base());
  await page.clock.install();
  await ready(page, fake);
  await field(page, "Title").fill("Saved title");
  const before = gets(fake);
  let held = () => {};
  const gate = new Promise<void>((ok) => (held = ok));
  let asked = 0;
  await page.route(`**/api/items/${ID}`, async (r) => {
    if (r.request().method() === "GET") {
      asked++;
      await gate;
    }
    await r.continue();
  });
  await save(page).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  await expect(page.getByText("Saved title").first()).toBeVisible();
  await expect.poll(() => asked).toBe(1);
  held();
  await advance(page, fake, 301); // longer than the item reader's 300 ms debounce
  await settled(page, fake);
  expect(gets(fake)).toBe(before + 1);
  expect(commands(fake).map((c) => c.kind)).toEqual(["edit-title"]);
});

test("Save during the re-read keeps another actor's change to an untouched field", async ({
  fake,
  page,
}) => {
  const other = engine(fake, base());
  await ready(page, fake);
  await field(page, "Title").fill("Mine");
  other({ model: "sonnet" });
  live(fake, "k-live-model");
  await save(page).click(); // before the 300 ms debounce fires
  await expect(page).toHaveURL(`/items/${ID}`);
  expect(commands(fake).map((c) => c.kind)).toEqual(["edit-title"]);
});

test("Edit · Planned", async ({ fake, page }) => {
  engine(fake, base());
  await ready(page, fake);
  await expect(page.getByRole("heading", { name: `Edit ${ID}` })).toBeAttached();
  await expect(page.locator(".px-form").getByText("Planned", { exact: true })).toBeVisible();
  await expect(field(page, "Title")).toHaveValue("Edit me");
  await expect(field(page, "Agent")).toHaveText("Claude");
  await expect(field(page, "Project")).not.toBeEditable();
  await expect(page.getByText("Fixed after create.").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Cancel" })).toBeVisible();
  await expect(save(page)).toBeEnabled();
});

test("Task retyped to Spec keeps its Auto Merge; Use default sends set-auto-merge null (R9.5)", async ({
  fake,
  page,
}) => {
  engine(fake, base());
  await ready(page, fake);
  await page.getByText("Spec", { exact: true }).click();
  const merge = page.getByRole("radiogroup", { name: "Auto Merge" });
  await expect(merge.getByRole("radio", { name: "Off", exact: true })).toBeChecked();
  await merge.getByRole("radio", { name: "Use default (currently Off)" }).check();
  await save(page).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  expect(commands(fake).map((c) => c.body)).toEqual([
    { kind: "edit-type", type: "spec" },
    { kind: "set-auto-merge", on: null },
  ]);
});

test("Task retyped to Spec starts Auto Approve at Use default", async ({ fake, page }) => {
  engine(fake, base());
  await ready(page, fake);
  await page.getByText("Spec", { exact: true }).click();
  const approve = page.getByRole("radiogroup", { name: "Auto Approve" });
  await expect(approve.getByRole("radio", { name: "Use default (currently On)" })).toBeChecked();
  await save(page).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  expect(commands(fake).map((c) => c.body)).toEqual([{ kind: "edit-type", type: "spec" }]);
});

test("Edit · In Progress: editable, then field-locked locks the field", async ({
  fake,
  page,
  allowed,
}) => {
  allowed.push(CONFLICT);
  engine(fake, base({ status: "in-progress" }), (c) =>
    c.kind === "edit-agent-model"
      ? ruleError({ "field-locked": { field: "agent", status: "in-progress" } })
      : null,
  );
  await ready(page, fake);
  await expect(page.locator(".px-form").getByText("In Progress", { exact: true })).toBeVisible();
  await expect(field(page, "Agent")).toHaveAttribute("aria-haspopup", "menu");
  await pick(page, "Agent", "Codex");
  await save(page).click();
  await expect(banner(page)).toContainText("1 field needs a fix");
  await expect(field(page, "Agent")).not.toBeEditable();
  await expect(page.getByText("Locked in In Progress.")).toBeVisible();
});

test.describe("in progress edit shows locks and assigned banner", () => {
  const AGENT = { agent: { handle: "claude-1", agent: "claude", model: "opus" } };
  const assigned = base({ status: "in-progress", assignee: AGENT });
  const assignedBanner = (page: Page) =>
    page.locator(".px-banner").filter({ hasText: "Assigned to claude" });
  const lockIcon = (page: Page, label: string) =>
    page.locator(".px-field", { has: field(page, label) }).locator(".px-field__box .px-icon");

  test("served locks: read-only from first paint, banner, Save skips locked fields", async ({
    fake,
    page,
  }) => {
    // Records whether any painted frame showed Agent editable once the form had its value.
    await page.addInitScript(() => {
      const w = window as { __agentEditable?: boolean };
      w.__agentEditable = false;
      const tick = () => {
        const label = [...document.querySelectorAll("label")].find(
          (l) => l.textContent === "Agent",
        );
        const input = label && document.getElementById(label.htmlFor);
        if (input instanceof HTMLInputElement && input.value && !input.readOnly)
          w.__agentEditable = true;
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
    engine(fake, { ...assigned, locks: ["agent", "model", "effort", "type", "assignee"] });
    await ready(page, fake);
    await expect(field(page, "Title")).toHaveValue("Edit me");
    for (const label of ["Agent", "Model"]) {
      await expect(field(page, label)).not.toBeEditable();
      await expect(lockIcon(page, label)).toBeVisible();
    }
    await expect(field(page, "Title")).toBeEditable();
    await expect(lockIcon(page, "Title")).toHaveCount(0);
    await expect(page.getByText("Locked in In Progress.").first()).toBeVisible();
    expect(
      await page.evaluate(() => (window as { __agentEditable?: boolean }).__agentEditable),
    ).toBe(false);

    await expect(assignedBanner(page)).toBeVisible();
    await expect(
      assignedBanner(page).getByRole("button", { name: "Move to Planned" }),
    ).toBeVisible();

    await field(page, "Title").fill("Only the title");
    await save(page).click();
    await expect(page).toHaveURL(`/items/${ID}`);
    expect(commands(fake).map((c) => c.body)).toEqual([
      { kind: "edit-title", title: "Only the title" },
    ]);
  });

  test("served lock merges with a learned field-locked refusal", async ({
    fake,
    page,
    allowed,
  }) => {
    allowed.push(CONFLICT);
    engine(fake, { ...assigned, locks: ["agent"] }, (c) =>
      c.kind === "edit-title"
        ? ruleError({ "field-locked": { field: "title", status: "in-progress" } })
        : null,
    );
    await ready(page, fake);
    await expect(field(page, "Agent")).not.toBeEditable();
    await expect(field(page, "Title")).toBeEditable();
    await field(page, "Title").fill("Refused title");
    await save(page).click();
    await expect(banner(page)).toContainText("1 field needs a fix");
    for (const label of ["Agent", "Title"]) {
      await expect(field(page, label)).not.toBeEditable();
      await expect(lockIcon(page, label)).toBeVisible();
      await expect(field(page, label)).toHaveAccessibleDescription("Locked in In Progress.");
    }
  });

  test("locks absent: fields editable, no assigned banner", async ({ fake, page }) => {
    engine(fake, assigned);
    await ready(page, fake);
    await expect(field(page, "Title")).toHaveValue("Edit me");
    await expect(field(page, "Agent")).toHaveAttribute("aria-haspopup", "menu");
    await expect(field(page, "Model")).toHaveAttribute("aria-haspopup", "menu");
    await expect(page.getByText("Locked in In Progress.")).toHaveCount(0);
    await expect(assignedBanner(page)).toHaveCount(0);
  });
});

test("Done is read-only with the Sealed banner and no Save", async ({ fake, page }) => {
  engine(fake, base({ status: "done" }));
  await ready(page, fake);
  await expect(page.getByText("This item is read-only.").first()).toBeVisible();
  await expect(page.getByRole("link", { name: `Open ${ID}` })).toHaveAttribute(
    "href",
    `/items/${ID}`,
  );
  await expect(save(page)).toHaveCount(0);
  await expect(field(page, "Title")).not.toBeEditable();
});

test("another login's item is read-only", async ({ fake, page }) => {
  engine(fake, base({ writable: false }));
  await ready(page, fake);
  await expect(
    page.getByText("This item is on another login's board. It can't be edited here."),
  ).toBeVisible();
  await expect(save(page)).toHaveCount(0);
  await expect(field(page, "Title")).not.toBeEditable();
});

test("not found", async ({ fake, page, allowed }) => {
  allowed.push("Failed to load resource: the server responded with a status of 404 (Not Found)");
  await page.route(/\/api\/items\/it_00000000ff$/, (r) =>
    r.fulfill({
      status: 404,
      contentType: "application/json",
      body: JSON.stringify({
        kind: "not-found",
        detail: { "not-found": { id: "it_00000000ff" } },
        message: "Not found: it_00000000ff",
      }),
    }),
  );
  await ready(page, fake, "/items/it_00000000ff/edit");
  await expect(page.getByRole("heading", { name: "Item not found" }).last()).toBeVisible();
  await expect(page.getByText("There is no item it_00000000ff on this board.")).toBeVisible();
});

test("load error, then Retry renders the form", async ({ fake, page }) => {
  engine(fake, base());
  const read = new RegExp(`/api/items/${ID}$`);
  await page.route(read, (r) => r.abort());
  await ready(page, fake);
  await expect(page.getByText("Can't load this item", { exact: true }).last()).toBeVisible();
  await page.unroute(read);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(field(page, "Title")).toHaveValue("Edit me");
});

test("gate change sends remove + add", async ({ fake, page }) => {
  engine(fake, base({ deps: [{ target: DEP, until: "start", addedAt: T0 }] }));
  await ready(page, fake);
  await pick(page, "Gate point", "until merge");
  await save(page).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  expect(commands(fake).map((c) => c.body)).toEqual([
    { kind: "remove-dependency", target: DEP },
    { kind: "add-dependency", target: DEP, until: "merge" },
  ]);
});

test("live change: edited field keeps mine with a note, untouched field follows", async ({
  fake,
  page,
}) => {
  engine(fake, base());
  await ready(page, fake);
  await field(page, "Title").fill("Mine");
  fake.setItem(base({ title: "Theirs", model: "sonnet" }));
  live(fake, "k-live-1");
  await expect(page.getByText("Changed to Theirs since you opened it.")).toBeVisible();
  await expect(field(page, "Title")).toHaveValue("Mine");
  await expect(field(page, "Model")).toHaveText("Sonnet");
});

test("item turns Done while editing -> read-only", async ({ fake, page }) => {
  engine(fake, base());
  await ready(page, fake);
  await field(page, "Title").fill("Mine");
  fake.setItem(base({ status: "done" }));
  live(fake, "k-live-done");
  await expect(page.getByText("This item is read-only.").first()).toBeVisible();
  await expect(save(page)).toHaveCount(0);
  await expect(field(page, "Title")).not.toBeEditable();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

const DEP2 = "it_0000000003";
const DEPS = [
  { target: DEP, until: "start" as const, addedAt: T0 },
  { target: DEP2, until: "start" as const, addedAt: T0 },
];
const depsField = (page: Page) => page.locator('[data-field="deps"]');

async function removeDep(page: Page, target: string) {
  await page.getByRole("button", { name: `More for ${target}` }).click();
  await page.getByRole("menuitem", { name: "Remove dependency" }).click();
}

test("F8: another actor's dependency change shows the note under Dependencies", async ({
  fake,
  page,
}) => {
  engine(fake, base({ deps: [DEPS[0]] }));
  await ready(page, fake);
  await removeDep(page, DEP);
  fake.setItem(base({ deps: DEPS }));
  live(fake, "k-live-deps");
  await expect(depsField(page)).toContainText("Changed since you opened it.");
  await save(page).click();
  await expect(page).toHaveURL(`/items/${ID}`);
});

test("F8: a partial dependency save shows no remote-change note for my own write", async ({
  fake,
  page,
  allowed,
}) => {
  allowed.push(CONFLICT);
  engine(fake, base({ deps: DEPS }), (c) =>
    c.kind === "add-dependency" ? ruleError({ "unknown-dependency": DEP2 }) : null,
  );
  await ready(page, fake);
  await removeDep(page, DEP);
  await pick(page, "Gate point", "until merge");
  await save(page).click();
  await expect(banner(page)).toContainText("Not saved: Dependencies.");
  await expect(depsField(page)).not.toContainText("Changed since you opened it.");
});

test("F9: leaving while Save is in flight is refused; the save then finishes", async ({
  fake,
  page,
}) => {
  engine(fake, base());
  await ready(page, fake);
  await field(page, "Title").fill("Mine");
  let held = () => {};
  const gate = new Promise<void>((ok) => (held = ok));
  await page.route(`**/api/items/${ID}/commands`, async (r) => {
    await gate;
    await r.continue();
  });
  await save(page).click();
  await expect(save(page)).toBeDisabled();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page).toHaveURL(EDIT);
  held();
  await expect(page).toHaveURL(`/items/${ID}`);
  expect(commands(fake).map((c) => c.kind)).toEqual(["edit-title"]);
});

test("F11: read-only Skip checkboxes look inactive", async ({ fake, page }) => {
  engine(fake, base({ status: "done" }));
  await ready(page, fake);
  const check = page.locator(".px-check").first();
  await expect(check).toHaveCSS("cursor", "default");
  const want = await page.evaluate(() => {
    const s = document.createElement("span");
    s.style.color = "var(--ink-disabled)";
    document.body.append(s);
    const c = getComputedStyle(s).color;
    s.remove();
    return c;
  });
  await expect(check).toHaveCSS("color", want);
});

test("F12: Remove dependency from the row menu moves focus, Save sends the removals", async ({
  fake,
  page,
}) => {
  engine(fake, base({ deps: DEPS }));
  await ready(page, fake);
  await removeDep(page, DEP);
  await expect(page.getByRole("button", { name: `More for ${DEP2}` })).toBeFocused();
  await removeDep(page, DEP2);
  await expect(page.getByRole("button", { name: "Add dependency" })).toBeFocused();
  await save(page).click();
  await expect(page).toHaveURL(`/items/${ID}`);
  expect(commands(fake).map((c) => c.body)).toEqual([
    { kind: "remove-dependency", target: DEP },
    { kind: "remove-dependency", target: DEP2 },
  ]);
});
