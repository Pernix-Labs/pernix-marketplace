import type { Locator, Page } from "@playwright/test";
import {
  AT,
  applied,
  attachment,
  capped,
  caseReviewed,
  createRefused,
  itemFor,
  merging,
  post,
  refusal,
  SPEC,
  tamperedItem,
  thread,
  UNREAD,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { collectErrors, expect, test } from "./test";

async function ready(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/board");
  await expect(page.locator(".px-conn--connected")).toBeVisible();
}

// Reach target by Tab from the start of main, proving it sits in the tab order.
async function tabTo(page: Page, target: Locator) {
  await page.locator("#main").focus();
  for (let i = 0; i < 60; i++) {
    await page.keyboard.press("Tab");
    if (await target.evaluate((el) => el === document.activeElement)) break;
  }
  await expect(target).toBeFocused();
}

test("skip link is the first Tab stop and moves focus to main", async ({ fake, page }) => {
  await ready(page, fake);
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
});

test("Tab order through the header and navigation", async ({ fake, page }, info) => {
  await ready(page, fake);
  const order =
    info.project.name === "mobile"
      ? ["Skip to content", "New item", "Board", "Needs you", "Project", "System"]
      : ["Skip to content", "Board", "Needs you", "Project", "System", "New item", "Account menu"];
  const inMain = () => page.evaluate(() => document.activeElement?.closest("main") != null);
  for (const name of order) {
    await page.keyboard.press("Tab");
    for (let i = 0; i < 100 && (await inMain()); i++) await page.keyboard.press("Tab");
    await expect(page.locator(":focus")).toHaveAccessibleName(new RegExp(`^${name}`));
  }
});

test("account menu: focus inside, arrows, Escape and Tab close it, focus returns", async ({
  fake,
  page,
}, info) => {
  test.skip(info.project.name === "mobile", "the account menu is desktop only");
  await ready(page, fake);
  const button = page.getByRole("button", { name: "Account menu" });
  await button.focus();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Account menu" });
  await expect(menu).toBeVisible();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitem", { name: "Copy pernix open" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio", { name: "Light" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(button).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(menu).toBeVisible();
  await expect(menu.getByRole("menuitemradio", { name: "System" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(menu).toHaveCount(0);
});

test("account menu: clicking the avatar again closes it", async ({ fake, page }, info) => {
  test.skip(info.project.name === "mobile", "the account menu is desktop only");
  await ready(page, fake);
  const button = page.getByRole("button", { name: "Account menu" });
  await button.click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toBeVisible();
  await button.click();
  await expect(page.getByRole("menu", { name: "Account menu" })).toHaveCount(0);
  await expect(button).toHaveAttribute("aria-expanded", "false");
});

test("session dialog traps focus, Escape closes, focus returns", async ({ fake, page }) => {
  await ready(page, fake);
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  fake.endSessions();
  const dialog = page.getByRole("dialog", { name: "Your session ended" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAttribute("aria-modal", "true");
  for (const key of ["Tab", "Tab", "Tab", "Shift+Tab", "Shift+Tab", "Shift+Tab"]) {
    await page.keyboard.press(key);
    expect(await dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  }
  expect(await page.locator(".px-header").evaluate((h) => h.closest("[inert]") !== null)).toBe(
    true,
  );
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(skip).toBeFocused();
});

test("landmarks and named controls", async ({ fake, page }) => {
  await ready(page, fake);
  await expect(page.getByRole("banner")).toHaveCount(1);
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("navigation")).toHaveCount(1);
  await expect(page.getByRole("navigation", { name: "Main" })).toHaveCount(1);
  const controls = page.locator("button, a[href]");
  expect(await controls.count()).toBeGreaterThan(0);
  for (const el of await controls.all()) await expect(el).toHaveAccessibleName(/\S/);
});

test("no horizontal scroll at 1440, 960, 800, 640, 393 and 320", async ({ fake, page }) => {
  await ready(page, fake);
  for (const width of [1440, 960, 800, 640, 393, 320]) {
    await page.setViewportSize({ width, height: 900 });
    // useMobile switches layouts at 640 px one effect after the resize.
    await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
    const [scroll, inner] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      innerWidth,
    ]);
    expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
  }
});

test.describe("item form", () => {
  const ID = "it_0000000001";
  const EDIT = `/items/${ID}/edit`;
  const title = (page: Page) => page.getByLabel("Title", { exact: true });
  const select = (page: Page, field: string) =>
    page.locator(`[data-field="${field}"] button.px-select`);
  const formBanner = (page: Page) => page.locator(".px-form__banner");

  async function open(page: Page, fake: Fake, path = "/items/new") {
    fake.setItem(itemFor("planned", { id: ID, title: "Edit me", assignee: "none" }));
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(path);
    await expect(title(page)).toBeVisible();
  }

  test("every control is labelled; helpers are linked by aria-describedby", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const controls = page.locator(
      "main :is(input:not([type=hidden]), textarea, button, [role=switch], a[href])",
    );
    expect(await controls.count()).toBeGreaterThan(0);
    for (const el of await controls.all()) await expect(el).toHaveAccessibleName(/\S/);
    for (const el of await page.locator("main [aria-describedby]").all()) {
      for (const id of ((await el.getAttribute("aria-describedby")) ?? "").split(/\s+/))
        await expect(page.locator(`[id="${id}"]`), `described by #${id}`).toHaveCount(1);
    }
  });

  test("refused create: aria-invalid, described error, banner focus and field links", async ({
    fake,
    context,
  }) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    fake.onCreate(() => ({ status: 409, body: createRefused(["title-valid", "model-set"]) }));
    await open(page, fake);
    await page.getByRole("button", { name: "Create item" }).click();
    const alert = formBanner(page).getByRole("alert");
    await expect(formBanner(page)).toBeFocused();
    await expect(alert).toContainText("2 fields need a fix");
    await expect(title(page)).toHaveAttribute("aria-invalid", "true");
    await expect(title(page)).toHaveAccessibleDescription(
      "A title is required. Up to 120 characters.",
    );
    await alert.getByRole("button", { name: "Title" }).click();
    await expect(title(page)).toBeFocused();
    await alert.getByRole("button", { name: "Model" }).click();
    expect(
      await page.evaluate(() => document.activeElement?.closest('[data-field="model"]') != null),
    ).toBe(true);
    expect(errors.filter((e) => !e.includes("status of 409 (Conflict)"))).toEqual([]);
  });

  test("Type radios change with arrow keys", async ({ fake, page }) => {
    await open(page, fake);
    const oneOff = page.getByRole("radio", { name: "One-Off" });
    const spec = page.getByRole("radio", { name: "Spec" });
    await oneOff.focus();
    await page.keyboard.press("ArrowRight");
    await expect(spec).toBeFocused();
    await expect(spec).toBeChecked();
    await page.keyboard.press("ArrowLeft");
    await expect(oneOff).toBeFocused();
    await expect(oneOff).toBeChecked();
  });

  test("Auto Merge is a switch toggled by Space", async ({ fake, page }) => {
    await open(page, fake);
    await page.getByRole("radio", { name: "Spec" }).check();
    const merge = page.getByRole("switch", { name: "Auto Merge" });
    await expect(merge).toHaveAttribute("aria-checked", "false");
    await merge.focus();
    await page.keyboard.press(" ");
    await expect(merge).toHaveAttribute("aria-checked", "true");
  });

  test("Escape closes a Select and the Deps picker, focus returns to the trigger", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const project = select(page, "project");
    await project.click();
    await expect(page.getByRole("menuitemradio", { name: "pernix", exact: true })).toBeVisible();
    // The menu (desktop) or sheet (mobile) takes focus one effect after it paints.
    await expect(project).not.toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menuitemradio")).toHaveCount(0);
    await expect(project).toBeFocused();

    const add = page.getByRole("button", { name: "Add dependency" });
    await add.click();
    await expect(page.getByRole("listbox", { name: "Add dependency" })).toBeVisible();
    await expect(add).not.toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("listbox", { name: "Add dependency" })).toHaveCount(0);
    await expect(add).toBeFocused();
  });

  test("Escape closes the Discard dialog, focus returns to Cancel", async ({ fake, page }) => {
    await open(page, fake, EDIT);
    await expect(title(page)).toHaveValue("Edit me");
    await title(page).fill("Changed");
    const cancel = page.getByRole("button", { name: "Cancel" });
    await cancel.click();
    const dialog = page.getByRole("dialog", { name: "Discard changes?" });
    await expect(dialog.getByRole("button", { name: "Keep editing" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(cancel).toBeFocused();
    await expect(page).toHaveURL(EDIT);
    await expect(title(page)).toHaveValue("Changed");
  });

  for (const path of ["/items/new", EDIT]) {
    test(`${path}: no horizontal scroll at 1440, 393 and 320`, async ({ fake, page }) => {
      await open(page, fake, path);
      for (const width of [1440, 393, 320]) {
        await page.setViewportSize({ width, height: 900 });
        await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
        await expect(title(page)).toBeVisible();
        const [scroll, inner] = await page.evaluate(() => [
          document.documentElement.scrollWidth,
          innerWidth,
        ]);
        expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
      }
    });
  }
});

/** axe is not installed: named controls, aria-describedby targets, modal dialogs with a name. */
async function structure(page: Page, scope: Locator) {
  const controls = scope.locator(
    ":is(input:not([type=hidden]), textarea, button, [role=switch], a[href]):not([hidden])",
  );
  expect(await controls.count()).toBeGreaterThan(0);
  for (const el of await controls.all()) await expect(el).toHaveAccessibleName(/\S/);
  for (const el of await scope.locator("[aria-describedby]").all()) {
    for (const id of ((await el.getAttribute("aria-describedby")) ?? "").split(/\s+/))
      await expect(page.locator(`[id="${id}"]`), `described by #${id}`).toHaveCount(1);
  }
  for (const d of await page.getByRole("dialog").all()) {
    await expect(d).toHaveAttribute("aria-modal", "true");
    await expect(d).toHaveAccessibleName(/\S/);
  }
}

test.describe("tampered item dialogs", () => {
  const TID = "it_7a3e000001";
  const inside = (d: ReturnType<Page["locator"]>) =>
    d.evaluate((el) => el.contains(document.activeElement));

  async function open(page: Page, fake: Fake) {
    fake.setItem(tamperedItem(TID));
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${TID}`);
    await expect(page.getByRole("button", { name: "Show changes" })).toBeVisible();
  }

  test("Show changes: Enter opens with focus inside, Escape closes, focus returns", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const show = page.getByRole("button", { name: "Show changes" });
    await tabTo(page, show);
    await page.keyboard.press("Enter");
    const changes = page.getByRole("dialog", { name: "Changes since sealing" });
    await expect(changes.getByRole("heading", { level: 3 }).first()).toBeVisible();
    await expect.poll(() => inside(changes)).toBe(true);
    await structure(page, changes);
    for (const key of ["Tab", "Tab", "Tab", "Shift+Tab"]) {
      await page.keyboard.press(key);
      expect(await inside(changes)).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(changes).toHaveCount(0);
    await expect(show).toBeFocused();
  });

  test("Restore: Enter opens with focus inside, Escape closes, focus returns, nothing sent", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const restore = page.getByRole("button", { name: "Restore sealed version" });
    await tabTo(page, restore);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Restore sealed version?" });
    await expect(dialog).toBeVisible();
    await expect.poll(() => inside(dialog)).toBe(true);
    await structure(page, dialog);
    for (const key of ["Tab", "Tab", "Tab", "Shift+Tab"]) {
      await page.keyboard.press(key);
      expect(await inside(dialog)).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(restore).toBeFocused();
    expect(fake.requests.filter((r) => r.startsWith("POST ") && r.includes("/seal/"))).toEqual([]);
  });
});

test.describe("locked edit page", () => {
  const ID = "it_0000000001";
  const AGENT = { agent: { handle: "claude-1", agent: "claude", model: "opus" } };

  test("locked fields are named, described by the lock helper; page structure holds", async ({
    fake,
    page,
  }) => {
    fake.setItem(
      itemFor("in-progress", {
        id: ID,
        title: "Locked",
        assignee: AGENT,
        locks: ["agent", "model", "effort", "type", "assignee"],
      }),
    );
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${ID}/edit`);
    const agent = page.getByLabel("Agent", { exact: true });
    await expect(agent).not.toBeEditable();
    await expect(agent).toHaveAccessibleDescription("Locked in In Progress.");
    await expect(page.getByLabel("Model", { exact: true })).toHaveAccessibleDescription(
      "Locked in In Progress.",
    );
    const move = page.getByRole("button", { name: "Move to Planned" });
    await expect(move).toBeVisible();
    await structure(page, page.locator("main"));
    await tabTo(page, move);
  });
});

test.describe("threads tab", () => {
  const ID = "it_0000000001";
  const TH = "th_000000000a";
  const BASE = `/items/${ID}/threads`;
  const PNG = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
    "base64",
  );
  const shot = attachment({
    id: "at_0000000001",
    name: "shot.png",
    media: "png",
    size: PNG.length,
    origin: { post: { thread: TH, post: "po_0000000002" } },
  });
  const AGENT = { agent: { handle: "w-1", agent: "claude", model: "opus", foreman: false } };
  const region = (page: Page) => page.getByRole("region", { name: "Pick a database?" });
  const reply = (page: Page) => page.getByLabel("Reply", { exact: true });

  async function open(page: Page, fake: Fake, path = `${BASE}?thread=${TH}`) {
    let v = itemFor("in-progress", {
      id: ID,
      title: "Threads a11y",
      attachments: [shot],
      threads: [
        thread({
          id: TH,
          posts: [
            post({ body: "Pick a database?", bodyHtml: "<p>Pick a database?</p>" }),
            post({
              id: "po_0000000002",
              author: AGENT,
              body: "Screenshot",
              bodyHtml: "<p>Screenshot</p>",
              images: [shot.id],
            }),
          ],
        }),
      ],
    });
    fake.setItem(v);
    fake.addAttachment(ID, shot, PNG);
    fake.onCommand((_id, body) => {
      const c = body as { kind: string; thread: string; post: { body: string } };
      if (c.kind !== "reply") return { status: 200, body: applied(v) };
      const np = post({
        id: "po_0000000099",
        body: c.post.body,
        bodyHtml: `<p>${c.post.body}</p>`,
      });
      v = {
        ...v,
        threads: v.threads.map((t) => (t.id === c.thread ? { ...t, posts: [...t.posts, np] } : t)),
      };
      fake.setItem(v);
      return { status: 200, body: applied(v, [{ post: { thread: c.thread, post: np.id } }]) };
    });
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(path);
    await expect(region(page)).toBeVisible();
  }

  test("tabs mark the current page with aria-current", async ({ fake, page }) => {
    await open(page, fake);
    const nav = page.getByRole("navigation", { name: "Item" });
    const overview = nav.getByRole("link", { name: "Overview" });
    const threads = nav.getByRole("link", { name: /^Threads/ });
    await expect(threads).toHaveAttribute("aria-current", "page");
    await expect(overview).not.toHaveAttribute("aria-current");
    await overview.click();
    await expect(overview).toHaveAttribute("aria-current", "page");
    await expect(threads).not.toHaveAttribute("aria-current");
  });

  test("posts are articles labelled by author and time; the thread has a polite live region", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    const posts = region(page).getByRole("article");
    await expect(posts).toHaveCount(2);
    await expect(posts.nth(0)).toHaveAccessibleName(/^You, .*\d\d:\d\d$/);
    await expect(posts.nth(1)).toHaveAccessibleName(/^claude · opus, .*\d\d:\d\d$/);
    const live = region(page).locator('[role="status"][aria-live="polite"]');
    await expect(live).toHaveCount(1);
    await expect(live).toHaveText("");
  });

  test("Unread row and posts have an Unread text alternative", async ({ fake, page, isMobile }) => {
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(`/items/${UNREAD}/threads`);
    const row = page.getByRole("link", { name: /^Retry budget for flaky CI/ });
    await expect(row).toHaveAccessibleName(/Unread/);
    await expect(page.getByRole("link", { name: /^Fixture post/ })).not.toHaveAccessibleName(
      /Unread/,
    );
    await row.click();
    const t = page.getByRole("region", { name: "Retry budget for flaky CI" });
    const posts = t.getByRole("article");
    await expect(posts).toHaveCount(3);
    await expect(posts.nth(0)).not.toContainText("Unread");
    await expect(posts.nth(1)).toContainText("Unread");
    await expect(posts.nth(2)).toContainText("Unread");
    expect(isMobile || (await page.locator(".px-tlist__unread").count()) <= 1).toBe(true);
  });

  test("New thread Title: label, helper and error description; Title before Message", async ({
    fake,
    page,
  }) => {
    await open(page, fake);
    await page.goto(`${BASE}?thread=new`);
    await expect(page.locator(".px-ed")).toBeVisible();
    const title = page.getByRole("textbox", { name: "Title", exact: true });
    await expect(title).toHaveAccessibleDescription("Every new comment starts its own thread.");
    await page.getByLabel("Message", { exact: true }).fill("Body");
    await title.focus();
    const seen: string[] = [];
    for (let i = 0; i < 30 && !seen.includes("Post"); i++) {
      await page.keyboard.press("Tab");
      seen.push(
        await page.evaluate(() => {
          const el = document.activeElement as HTMLElement | null;
          return el?.id ? (document.querySelector(`label[for="${el.id}"]`)?.textContent ?? "") : "";
        }),
        await page.evaluate(() => document.activeElement?.textContent ?? ""),
      );
    }
    expect(seen.indexOf("Message")).toBeGreaterThan(-1);
    expect(seen.indexOf("Message")).toBeLessThan(seen.indexOf("Post"));
    await title.fill("x".repeat(121));
    await expect(title).toHaveAttribute("aria-invalid", "true");
    await expect(title).toHaveAccessibleDescription("Title allows at most 120 characters.");
    await expect(page.getByRole("button", { name: "Post", exact: true })).toBeDisabled();
  });

  test("upload rows: progressbar while uploading, alert on refusal", async ({ fake, context }) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await open(page, fake);
    await reply(page).click();
    await expect(page.locator(".px-ed")).toBeVisible();
    const paste = (name: string, bytes: number[]) =>
      reply(page).evaluate(
        (el, f) => {
          const dt = new DataTransfer();
          dt.items.add(new File([new Uint8Array(f.bytes)], f.name, { type: "image/png" }));
          el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true }));
        },
        { name, bytes },
      );
    const release = fake.hold(`/api/items/${ID}/uploads`);
    await paste("held.png", [...PNG]);
    await expect(page.getByRole("progressbar")).toHaveAccessibleName(/\S/);
    release();
    await expect(page.getByRole("progressbar")).toHaveCount(0);
    fake.onUpload(() => refusal({ "too-large": 1024 }));
    await paste("big.png", Array(2048).fill(1));
    await expect(page.locator(".px-upload").getByRole("alert")).toHaveText("2 KB · limit is 1 KB");
    expect(errors.filter((e) => !e.includes("status of 413"))).toEqual([]);
  });

  test("keyboard-only reply: Tab to Reply, type, Tab to the button, Enter", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "keyboard-only reply is desktop only");
    await open(page, fake);
    const tabTo = async (done: () => Promise<boolean>) => {
      for (let i = 0; i < 100 && !(await done()); i++) await page.keyboard.press("Tab");
    };
    await tabTo(() => reply(page).evaluate((el) => el === document.activeElement));
    await expect(reply(page)).toBeFocused();
    await expect(page.locator(".px-ed")).toBeVisible();
    await expect(reply(page)).toBeFocused();
    await page.keyboard.type("Postgres, by keyboard.");
    const send = page.getByRole("button", { name: "Reply", exact: true });
    await tabTo(() => send.evaluate((el) => el === document.activeElement));
    await expect(send).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(region(page).getByRole("article")).toHaveCount(3);
    await expect(region(page).getByRole("article").last()).toContainText("Postgres, by keyboard.");
    // F8: your own post is not announced as new; the region last said Sending.
    await expect(region(page).locator('[role="status"][aria-live="polite"]')).not.toContainText(
      "New post from",
    );
  });

  test("ImageView: Escape closes, focus returns to the thumbnail", async ({ fake, page }) => {
    await open(page, fake);
    const thumb = region(page).getByRole("button", { name: "shot.png" });
    await thumb.focus();
    await page.keyboard.press("Enter");
    const view = page.getByRole("dialog", { name: "shot.png" });
    await expect(view).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(view).toHaveCount(0);
    await expect(thumb).toBeFocused();
  });

  test("Discard: Escape keeps the draft, focus returns to the link", async ({ fake, page }) => {
    await open(page, fake);
    await reply(page).click();
    await expect(page.locator(".px-ed")).toBeVisible();
    await reply(page).pressSequentially("Unsent");
    const overview = page.getByRole("navigation", { name: "Item" }).getByRole("link", {
      name: "Overview",
    });
    await overview.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Discard changes?" });
    await expect(dialog.getByRole("button", { name: "Keep editing" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(overview).toBeFocused();
    await expect(page).toHaveURL(`${BASE}?thread=${TH}`);
    await expect(reply(page)).toHaveValue("Unsent");
  });

  test("no horizontal scroll at 1440, 393 and 320", async ({ fake, page }) => {
    await open(page, fake);
    for (const width of [1440, 393, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
      await expect(region(page)).toBeVisible();
      const [scroll, inner] = await page.evaluate(() => [
        document.documentElement.scrollWidth,
        innerWidth,
      ]);
      expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
    }
  });
});

test.describe("docs, reports and annotation", () => {
  const DOCS = `/items/${SPEC}/docs?doc=design`;
  const DESIGN = `/items/${SPEC}/attachments/${AT.design}`;
  const nav = (page: Page) => page.getByRole("navigation", { name: "Item" });
  const live = (page: Page, text: string) =>
    page.locator('[role="status"][aria-live="polite"]', { hasText: text });
  const dialog = (page: Page) => page.getByRole("dialog");
  const headerButton = (page: Page, name: string) =>
    page.locator(".px-ihead__actions button", { hasText: new RegExp(`^${name}$`) });

  async function open(page: Page, fake: Fake, path: string) {
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto(path);
  }
  const tabTo = async (page: Page, target: ReturnType<Page["locator"]>) => {
    const on = () => target.evaluate((el) => el === document.activeElement).catch(() => false);
    for (let i = 0; i < 100 && !(await on()); i++) await page.keyboard.press("Tab");
    await expect(target).toBeFocused();
  };

  test("aria-current on tabs, doc switcher and report rows", async ({ fake, page, isMobile }) => {
    await open(page, fake, DOCS);
    const docs = nav(page).getByRole("link", { name: "Docs", exact: true });
    const reports = nav(page).getByRole("link", { name: /^Reports/ });
    await expect(docs).toHaveAttribute("aria-current", "page");
    await expect(reports).not.toHaveAttribute("aria-current");
    const switcher = page.getByRole("navigation", { name: "Spec docs" });
    await expect(switcher.getByRole("link", { name: /Design/ })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await expect(switcher.getByRole("link", { name: /Requirements/ })).not.toHaveAttribute(
      "aria-current",
    );
    await reports.click();
    await expect(reports).toHaveAttribute("aria-current", "page");
    await expect(docs).not.toHaveAttribute("aria-current");
    if (isMobile) return;
    const rows = page.locator(".px-rlist__row[href]");
    await expect(rows.filter({ hasText: /^Phase 2 · run 1/ })).toHaveAttribute(
      "aria-current",
      "true",
    );
    await rows.filter({ hasText: /^Round 1/ }).click();
    await expect(rows.filter({ hasText: /^Round 1/ })).toHaveAttribute("aria-current", "true");
    await expect(rows.filter({ hasText: /^Phase 2 · run 1/ })).not.toHaveAttribute("aria-current");
  });

  test("keyboard-only annotate: gutter, Shift+Arrow, Enter, save; announced", async ({
    fake,
    page,
    isMobile,
  }) => {
    test.skip(isMobile, "keyboard-only annotate is desktop only");
    await open(page, fake, DESIGN);
    const gutter = page.getByRole("button", { name: "Line 3", exact: true });
    await tabTo(page, gutter);
    await page.keyboard.press("Enter");
    await expect(gutter).toHaveAttribute("aria-pressed", "true");
    await expect(page.locator(".px-selbar")).toContainText("Line 3");
    await page.keyboard.press("Shift+ArrowDown");
    await expect(page.locator(".px-selbar")).toContainText("Lines 3–4");
    await expect(page.getByRole("button", { name: "Line 4", exact: true })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await page.keyboard.press("Shift+ArrowDown");
    await expect(page.locator(".px-selbar")).toContainText("Lines 3–8");
    await page.keyboard.press("Enter");
    const note = page.getByRole("textbox", { name: "Note" });
    await tabTo(page, note);
    await page.keyboard.type("By keyboard");
    await tabTo(page, page.getByRole("button", { name: "Save", exact: true }));
    await page.keyboard.press("Enter");
    await expect(page.locator(".px-note", { hasText: "By keyboard" })).toBeVisible();
    await expect(live(page, "Note saved")).toBeAttached();
    expect(fake.commands().map((c) => c.body)).toEqual([
      { kind: "add-note", target: AT.design, lines: { start: 3, end: 8 }, body: "By keyboard" },
    ]);
  });

  test("keyboard-only approve; announced", async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "keyboard-only approve is desktop only");
    await open(page, fake, DOCS);
    await expect(page.locator(".px-docs__body h1")).toHaveText("design.md");
    await tabTo(page, page.getByRole("button", { name: "Approve", exact: true }));
    await page.keyboard.press("Enter");
    await expect(dialog(page).getByRole("button", { name: "Cancel" })).toBeFocused();
    await tabTo(page, dialog(page).getByRole("button", { name: "Approve Design" }));
    await page.keyboard.press("Enter");
    await expect(dialog(page)).toHaveCount(0);
    await expect(page.locator(".px-dochead__head")).toContainText("DesignApproved");
    await expect(live(page, "Design approved.")).toBeAttached();
  });

  test("Request changes: Sending is disabled, Sent is a status", async ({ fake, page }) => {
    await open(page, fake, DESIGN);
    const bar = page.locator(".px-reqbar");
    const release = fake.hold(`/api/items/${SPEC}/commands`);
    await bar.getByRole("button", { name: "Request changes" }).click();
    await expect(bar.getByRole("button", { name: "Sending…" })).toBeDisabled();
    release();
    await expect(page.getByRole("status").filter({ hasText: "Changes requested." })).toHaveText(
      new RegExp(`Agents watching ${SPEC} were notified.`),
    );
  });

  const DIALOGS = [
    {
      name: "Approve",
      v: null,
      path: DOCS,
      trigger: (page: Page) => page.getByRole("button", { name: "Approve", exact: true }),
      confirm: "Approve Design",
      focus: (page: Page) => dialog(page).getByRole("button", { name: "Cancel" }),
      done: (page: Page) => expect(live(page, "Design approved.")).toBeAttached(),
    },
    {
      name: "Approve merge",
      v: merging,
      path: `/items/${merging.id}`,
      trigger: (page: Page) => headerButton(page, "Approve merge"),
      confirm: "Approve merge",
      focus: (page: Page) => dialog(page).getByRole("button", { name: "Cancel" }),
      done: (page: Page) => expect(headerButton(page, "Approve merge")).toHaveCount(0),
    },
    {
      name: "Override",
      v: capped(),
      path: `/items/${capped().id}`,
      trigger: (page: Page) => headerButton(page, "Override"),
      confirm: "Override",
      focus: (page: Page) => dialog(page).getByRole("textbox", { name: "Reason" }),
      done: (page: Page) => expect(headerButton(page, "Override")).toHaveCount(0),
    },
  ];

  for (const d of DIALOGS)
    test(`${d.name}: open focus, Escape idle and busy returns focus, held 200 still updates`, async ({
      fake,
      page,
    }) => {
      if (d.v) fake.setItem(d.v);
      await open(page, fake, d.path);
      const trigger = d.trigger(page);
      await trigger.focus();
      await page.keyboard.press("Enter");
      await expect(d.focus(page)).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(dialog(page)).toHaveCount(0);
      await expect(trigger).toBeFocused();

      await page.keyboard.press("Enter");
      await expect(d.focus(page)).toBeFocused();
      if (d.name === "Override") await page.keyboard.type("One more round");
      const release = fake.hold(`/api/items/${d.v?.id ?? SPEC}/commands`);
      await dialog(page).getByRole("button", { name: d.confirm, exact: true }).click();
      await expect(dialog(page).getByRole("button", { name: /…$/ })).toBeDisabled();
      await page.keyboard.press("Escape");
      await expect(dialog(page)).toHaveCount(0);
      await expect(trigger).toBeFocused();
      const sends = () =>
        fake.requests.filter((r) => r.startsWith("POST ") && r.endsWith("/commands"));
      expect(sends()).toHaveLength(1);
      release();
      await d.done(page);
      expect(sends()).toHaveLength(1);
    });

  const VIEWS = [
    [DOCS, ".px-docs__body h1"],
    [`/items/${SPEC}/reports?report=${AT.run1}`, ".px-runtable"],
    [DESIGN, ".px-note"],
  ] as const;

  test("no horizontal scroll at 1440, 393 and 320", async ({ fake, page }) => {
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    for (const [path, shown] of VIEWS) {
      await page.goto(path);
      for (const width of [1440, 393, 320]) {
        await page.setViewportSize({ width, height: 900 });
        await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
        await expect(page.locator(shown).first()).toBeVisible();
        const [scroll, inner] = await page.evaluate(() => [
          document.documentElement.scrollWidth,
          innerWidth,
        ]);
        expect(scroll, `scrollWidth of ${path} at ${width}`).toBeLessThanOrEqual(inner);
      }
    }
  });

  test("no horizontal scroll with the Test cases card at 1440, 393 and 320", async ({
    fake,
    page,
  }) => {
    fake.setItem(caseReviewed);
    await open(page, fake, `/items/${SPEC}/reports?report=${AT.caseReview}`);
    for (const width of [1440, 393, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await expect(page.locator(width < 640 ? ".px-mhead" : ".px-topbar")).toBeVisible();
      await expect(page.locator(".px-casetable")).toBeVisible();
      const [scroll, inner] = await page.evaluate(() => [
        document.documentElement.scrollWidth,
        innerWidth,
      ]);
      expect(scroll, `scrollWidth at ${width}`).toBeLessThanOrEqual(inner);
    }
  });

  test("dark frames: docs, reports and annotation use the dark palette", async ({ fake, page }) => {
    const canvas = () =>
      page.evaluate(() => getComputedStyle(document.body).backgroundColor.trim());
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    for (const [path, shown] of VIEWS) {
      await page.emulateMedia({ colorScheme: "light" });
      await page.goto(path);
      await expect(page.locator(shown).first()).toBeVisible();
      const light = await canvas();
      await page.emulateMedia({ colorScheme: "dark" });
      await expect.poll(canvas, `${path} dark canvas`).not.toBe(light);
    }
  });
});
