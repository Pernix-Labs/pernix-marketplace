import type { Page } from "@playwright/test";
import type { CommandKind, ItemView, PostView, ThreadView } from "../src/api";
import {
  applied,
  attachment,
  event,
  itemFor,
  post,
  refusal,
  renderPayload,
  type ThreadOp,
  thread,
  UNREAD,
  unread,
  unreadAgent,
} from "./fake/fixtures";
import type { CommandReply, Fake } from "./fake/server";
import { collectErrors, expect, test as shared } from "./test";

const test = shared.extend<{ allowed: RegExp[] }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  allowed: async ({}, use) => use([]),
  page: async ({ context, allowed }, use) => {
    const page = await context.newPage();
    const errors = await collectErrors(page);
    await use(page);
    for (const x of allowed)
      expect(
        errors.some((e) => x.test(e)),
        `expected console error: ${x}`,
      ).toBe(true);
    expect(
      errors.filter((e) => !allowed.some((x) => x.test(e))),
      "console errors, page errors or CSP violations",
    ).toEqual([]);
  },
});
const status = (n: number) =>
  new RegExp(`^Failed to load resource: the server responded with a status of ${n} `);

const T0 = 1_795_000_000_000;
const ID = "it_0000000001";
const BASE = `/items/${ID}/threads`;
const AGENT = { agent: { handle: "w-1", agent: "claude", model: "opus", foreman: false } };
const YOURS = "th_000000000a";
const AGENTS = "th_000000000b";
const DONE = "th_000000000c";
// Pasted images are real PNGs: Playwright's trace recorder fetches a blob: image that does not decode, and the CSP refuses that fetch.
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
  "base64",
);

const p = (id: string, author: PostView["author"], at: number, body: string, needsReply = false) =>
  post({ id, author, at, body, bodyHtml: `<p>${body}</p>`, needsReply });

const THREADS: ThreadView[] = [
  thread({
    id: YOURS,
    posts: [
      p("po_0000000001", "human", T0, "Which database should we use?", true),
      p("po_0000000002", AGENT, T0 + 60_000, "Postgres or SQLite. Your call?", true),
    ],
  }),
  thread({
    id: AGENTS,
    posts: [
      p("po_0000000003", AGENT, T0 + 120_000, "Ready for review?"),
      p("po_0000000004", "human", T0 + 180_000, "Check the tests first.", true),
    ],
  }),
  thread({
    id: DONE,
    state: { resolved: { by: "human", at: T0 + 240_000, note: null } },
    posts: [p("po_0000000005", "human", T0 + 200_000, "Rename the flag.")],
  }),
];
const TURN = { kind: "waiting-human" as const, reason: { "thread-turn": YOURS }, raisedAt: T0 };

const html = (b: string) => `<p>${b.replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")}</p>`;

function world(fake: Fake, o: Partial<ItemView> = {}) {
  let v: ItemView = itemFor("in-progress", {
    id: ID,
    title: "Threads item",
    threads: THREADS,
    flags: [TURN],
    ...o,
  });
  fake.setItem(v);
  let n = 100;
  const put = (x: ItemView) => {
    v = x;
    fake.setItem(x);
  };
  const add = (
    t: string,
    author: PostView["author"],
    body: string,
    images: string[] = [],
    id = `po_${n++}`,
  ) => {
    const np = { ...p(id, author, Date.now(), body), bodyHtml: html(body), images };
    put({
      ...v,
      threads: v.threads.map((x) => (x.id === t ? { ...x, posts: [...x.posts, np] } : x)),
    });
    return np;
  };
  const apply = (_id: string, body: unknown): CommandReply => {
    const c = body as CommandKind;
    if (c.kind === "reply") {
      const post = `po_${n++}`;
      const imgs = c.post.images.map((a) =>
        attachment({
          ...a,
          id: `at_${n++}`,
          kind: "image",
          origin: { post: { thread: c.thread, post } },
        }),
      );
      put({ ...v, attachments: [...v.attachments, ...imgs] });
      const np = add(
        c.thread,
        "human",
        c.post.body,
        imgs.map((a) => a.id),
        post,
      );
      const ops: ThreadOp[] = [
        { post: { thread: c.thread, post: np.id } },
        ...imgs.map((a) => ({ "attachment-added": a.id })),
      ];
      return { status: 200, body: applied(v, ops) };
    }
    if (c.kind === "open-thread") {
      const t = `th_${String(n++).padStart(10, "0")}`;
      const first = { ...p(`po_${n++}`, "human", Date.now(), c.body), bodyHtml: html(c.body) };
      put({
        ...v,
        threads: [...v.threads, thread({ id: t, posts: [first], title: c.title ?? null })],
      });
      return {
        status: 200,
        body: applied(v, [{ "thread-opened": { thread: t, post: first.id } }]),
      };
    }
    if (c.kind === "resolve-thread" || c.kind === "reopen-thread") {
      const state: ThreadView["state"] =
        c.kind === "resolve-thread"
          ? { resolved: { by: "human", at: Date.now(), note: null } }
          : "open";
      put({ ...v, threads: v.threads.map((x) => (x.id === c.thread ? { ...x, state } : x)) });
      return { status: 200, body: applied(v) };
    }
    return { status: 200, body: applied(v) };
  };
  fake.onCommand(apply);
  return { view: () => v, apply, add, put };
}

async function signIn(page: Page, fake: Fake, path = BASE) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
}

const opened = (page: Page, title: string) => page.getByRole("region", { name: title });
const list = (page: Page) => page.getByRole("region", { name: "Thread list" });
const reply = (page: Page) => page.getByLabel("Reply", { exact: true });
const replyButton = (page: Page) => page.getByRole("button", { name: "Reply", exact: true });
const replies = (fake: Fake) =>
  fake.mutations().filter((m) => (m.body as { kind?: string } | null)?.kind === "reply");

async function compose(page: Page, text: string) {
  await reply(page).click();
  await expect(page.locator(".px-ed")).toBeVisible();
  await reply(page).fill(text);
}

async function paste(page: Page, name: string, bytes: Buffer, type = "image/png") {
  await reply(page).evaluate(
    (el, f) => {
      const dt = new DataTransfer();
      dt.items.add(new File([new Uint8Array(f.bytes)], f.name, { type: f.type }));
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true }));
    },
    { name, bytes: [...bytes], type },
  );
}

test.describe("05 states", () => {
  test("Thread list", async ({ fake, page, isMobile }) => {
    world(fake);
    await signIn(page, fake);
    const rows = list(page).getByRole("listitem");
    await expect(list(page).getByRole("listitem").getByRole("link")).toHaveCount(3);
    await expect(rows.nth(0)).toContainText("Check the tests first.");
    await expect(rows.nth(1)).toContainText("Which database should we use?");
    await expect(rows.nth(1)).toContainText("Waiting on you");
    await expect(rows.nth(2)).toContainText("Resolved");
    await expect(list(page).getByRole("heading")).toHaveText("Threads (3)");
    await expect(list(page)).not.toContainText("3 threads");
    if (isMobile) await expect(page.getByText("Pick a thread")).toHaveCount(0);
    else await expect(page.getByText("Pick a thread")).toBeVisible();
  });

  test("Open thread your turn (and mobile list -> thread -> back)", async ({
    fake,
    page,
    isMobile,
  }) => {
    world(fake);
    await signIn(page, fake);
    await list(page)
      .getByRole("link", { name: /Which database/ })
      .click();
    await expect(page).toHaveURL(`${BASE}?thread=${YOURS}`);
    const t = opened(page, "Which database should we use?");
    await expect(t).toContainText("2 posts · Your turn");
    await expect(t.getByRole("article")).toHaveCount(2);
    await expect(t.getByRole("button", { name: "Resolve" })).toBeEnabled();
    await expect(reply(page)).toHaveAttribute("placeholder", "Reply in thread…");
    if (isMobile) {
      await expect(list(page)).toHaveCount(0);
      await page.getByRole("link", { name: "Threads", exact: true }).last().click();
      await expect(list(page)).toBeVisible();
    } else
      await expect(list(page).locator('[aria-current="true"]')).toContainText("Which database");
  });

  test("Open thread your turn · Dark", async ({ fake, page }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    world(fake);
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    const t = opened(page, "Which database should we use?");
    await expect(t).toContainText("Your turn");
    const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const [r, g, b] = (bg.match(/\d+/g) ?? []).map(Number);
    expect(r + g + b, `dark body background, got ${bg}`).toBeLessThan(3 * 96);
  });

  test("Resolve and Reopen", async ({ fake, page }) => {
    world(fake);
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    const t = opened(page, "Which database should we use?");
    await t.getByRole("button", { name: "Resolve" }).click();
    await expect(t).toContainText("Resolved by you");
    await expect(reply(page)).toHaveCount(0);
    await expect(t.getByText("Reply", { exact: true })).toHaveCount(0);
    await expect(t).not.toContainText("Reopen it to reply");
    await t.getByRole("button", { name: "Reopen" }).click();
    await expect(t.getByRole("button", { name: "Resolve" })).toBeVisible();
    await expect(reply(page)).toBeVisible();
  });

  test("Resolve hides a loaded editor; Reopen gives the unsent reply back (P156)", async ({
    fake,
    page,
  }) => {
    world(fake);
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    const t = opened(page, "Which database should we use?");
    await compose(page, "Not sent yet");
    await t.getByRole("button", { name: "Resolve" }).click();
    await expect(t).toContainText("Resolved by you");
    await expect(reply(page)).toHaveCount(0);
    await expect(page.locator(".px-ed")).toHaveCount(0);
    await t.getByRole("button", { name: "Reopen" }).click();
    await expect(reply(page)).toHaveValue("Not sent yet");
  });

  test("New thread", async ({ fake, page }) => {
    world(fake);
    await signIn(page, fake);
    await page.getByRole("link", { name: "New thread" }).click();
    await expect(page).toHaveURL(`${BASE}?thread=new`);
    const box = page.getByRole("region", { name: "New thread" });
    await expect(box).toContainText("Every new comment starts its own thread.");
    const msg = page.getByLabel("Message", { exact: true });
    await expect(page.locator(".px-ed")).toBeVisible();
    await msg.fill("Should we ship on Friday?");
    await page.getByRole("button", { name: "Post", exact: true }).click();
    await expect(page).toHaveURL(/\?thread=th_\d{10}$/);
    await expect(opened(page, "Should we ship on Friday?")).toContainText("1 post");
    const opens = fake
      .mutations()
      .filter((m) => (m.body as { kind: string }).kind === "open-thread");
    expect(opens).toHaveLength(1);
  });

  test("Agent's turn reply sending (fake holds command)", async ({ fake, page }) => {
    world(fake);
    await signIn(page, fake, `${BASE}?thread=${AGENTS}`);
    const t = opened(page, "Ready for review?");
    await expect(t).toContainText("claude's turn");
    await compose(page, "Tests pass now.");
    const release = fake.hold(`/api/items/${ID}/commands`);
    await replyButton(page).click();
    const pending = t.getByRole("article", { name: "You, now" });
    await expect(pending).toContainText("Tests pass now.");
    await expect(pending).toContainText("Sending");
    await expect(t.locator('[role="status"][aria-live="polite"]')).toHaveText("Sending");
    await expect(pending.getByRole("button", { name: "Retry" })).toHaveCount(0);
    await expect(reply(page)).toHaveValue("");
    release();
    await expect(pending).toHaveCount(0);
    await expect(t.getByRole("article")).toHaveCount(3);
    await expect(t.getByRole("article").last()).toContainText("Tests pass now.");
  });

  test("Reply failed (socket destroyed) + Retry sends one mutation per key", async ({
    fake,
    page,
  }) => {
    const w = world(fake);
    // Chrome resends a POST once on a dropped socket, so drop until the failure shows.
    let dropping = true;
    fake.onCommand((id, b) => (dropping ? "destroy" : w.apply(id, b)));
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    const t = opened(page, "Which database should we use?");
    await compose(page, "SQLite, single writer.");
    await replyButton(page).click();
    const pending = t.getByRole("article", { name: "You, now" });
    await expect(pending).toContainText("Couldn't send.");
    await expect(t.locator('[role="status"][aria-live="polite"]')).toHaveText("Couldn't send.");
    const retry = pending.getByRole("button", { name: "Retry" });
    await expect(retry).toBeVisible();
    dropping = false;
    await retry.click();
    await expect(pending).toHaveCount(0);
    await expect(t.getByRole("article")).toHaveCount(3);
    const keys = replies(fake).map((m) => m.key);
    expect(keys.length).toBeGreaterThanOrEqual(2);
    expect(new Set(keys).size, "every send of one reply uses one key").toBe(1);
    expect(w.view().threads.find((x) => x.id === YOURS)?.posts).toHaveLength(3);
  });

  test("Resolved item Done", async ({ fake, page }) => {
    world(fake, { status: "done" });
    await signIn(page, fake, `${BASE}?thread=${DONE}`);
    const t = opened(page, "Rename the flag.");
    await expect(t).toContainText("Resolved by you");
    await expect(t.getByRole("button", { name: /Resolve|Reopen/ })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "New thread" })).toHaveCount(0);
    await expect(reply(page)).toHaveCount(0);
  });

  test("No threads yet", async ({ fake, page, isMobile }) => {
    world(fake, { threads: [], flags: [] });
    await signIn(page, fake);
    await expect(page.getByText("No threads yet")).toBeVisible();
    await expect(page.getByText(/^Ask a question or leave a decision here/)).toContainText(
      isMobile ? "Each comment starts its own thread." : "the assignee is notified",
    );
    await page.getByRole("link", { name: "Start a thread" }).click();
    await expect(page).toHaveURL(`${BASE}?thread=new`);
    await expect(page.getByRole("region", { name: "New thread" })).toBeVisible();
  });

  test("Reply with formatting", async ({ fake, page }) => {
    world(fake);
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    await compose(page, "Use sqlite");
    await reply(page).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(4, 10));
    await reply(page).press("Control+b");
    await expect(reply(page)).toHaveValue("Use **sqlite**");
    await replyButton(page).click();
    const t = opened(page, "Which database should we use?");
    await expect(t.getByRole("article").last().locator("strong")).toHaveText("sqlite");
    expect((replies(fake)[0].body as { post: { body: string } }).post.body).toBe("Use **sqlite**");
  });

  test("Reply preview", async ({ fake, page }) => {
    world(fake);
    fake.onRender((b) => ({
      status: 200,
      body: { html: html((b as { markdown: string }).markdown) },
    }));
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    await compose(page, "**Postgres** then");
    await page.getByRole("button", { name: "Preview" }).click();
    await expect(page.locator(".px-ed__preview strong")).toHaveText("Postgres");
    await page.getByRole("button", { name: "Write" }).click();
    await expect(reply(page)).toHaveValue("**Postgres** then");
  });

  test("Image pasted uploading (fake holds upload), then Reply posted with an image", async ({
    fake,
    page,
  }) => {
    world(fake);
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    await compose(page, "Screenshot attached");
    const release = fake.hold(`/api/items/${ID}/uploads`);
    await paste(page, "shot.png", PNG);
    await expect(page.getByRole("progressbar")).toBeVisible();
    await expect(page.locator(".px-upload")).toContainText(`shot.png`);
    await expect(page.locator(".px-upload")).toContainText("Uploading");
    await expect(reply(page)).toHaveValue("Screenshot attached");
    await expect(replyButton(page)).toBeDisabled();
    release();
    await expect(page.getByRole("progressbar")).toHaveCount(0);
    await expect(replyButton(page)).toBeEnabled();
    await replyButton(page).click();
    const last = opened(page, "Which database should we use?").getByRole("article").last();
    await expect(last).toContainText("Screenshot attached");
    const img = last.locator("img");
    await expect(img).toHaveAttribute("alt", "shot.png");
    await expect
      .poll(() => img.evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth))
      .toBe(1);
    const sent = replies(fake)[0].body as { post: { images: { name: string; media: string }[] } };
    expect(sent.post.images).toEqual([expect.objectContaining({ name: "shot.png", media: "png" })]);
  });

  test("Image upload failed (too-large {limit})", async ({ fake, page, allowed }) => {
    allowed.push(status(413));
    world(fake);
    fake.onUpload(() => refusal({ "too-large": 1024 }));
    await signIn(page, fake, `${BASE}?thread=${YOURS}`);
    await compose(page, "Big one");
    await paste(page, "big.png", Buffer.concat([PNG, Buffer.alloc(2048 - PNG.length)]));
    const row = page.locator(".px-upload");
    await expect(row.getByRole("alert")).toHaveText("2 KB · limit is 1 KB");
    await expect(row.getByRole("button", { name: "Retry" })).toBeVisible();
    await expect(replyButton(page)).toBeDisabled();
    await row.getByRole("button", { name: "Remove" }).click();
    await expect(row).toHaveCount(0);
    await expect(replyButton(page)).toBeEnabled();
  });
});

test("a refusal after Retry restores the text and the image rows", async ({
  fake,
  page,
  allowed,
}) => {
  allowed.push(status(422));
  world(fake);
  let reply_: CommandReply = "destroy";
  fake.onCommand(() => reply_);
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  await compose(page, "With a picture");
  await paste(page, "shot.png", PNG);
  // The upload finished before Reply.
  await expect(page.locator(".px-upload")).toContainText("shot.png");
  await expect(page.getByRole("progressbar")).toHaveCount(0);
  await expect(replyButton(page)).toBeEnabled();
  await replyButton(page).click();
  const pending = page.getByRole("article", { name: "You, now" });
  await expect(pending).toContainText("Couldn't send.");
  await expect(page.locator(".px-upload")).toHaveCount(0);
  reply_ = refusal("image-rejected");
  await pending.getByRole("button", { name: "Retry" }).click();
  await expect(pending).toHaveCount(0);
  await expect(reply(page)).toHaveValue("With a picture");
  await expect(page.locator(".px-upload")).toContainText("shot.png");
  await expect(page.locator(".px-composer__err[role=alert]")).not.toBeEmpty();
});

test("thread-resolved refusal gives the text back; it waits for Reopen (F1, P156)", async ({
  fake,
  page,
  allowed,
}) => {
  allowed.push(status(409));
  const w = world(fake);
  fake.onCommand((id, b) =>
    (b as CommandKind).kind === "reply" ? refusal("thread-resolved") : w.apply(id, b),
  );
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  await expect.poll(() => fake.streams()).toBe(1);
  await compose(page, "Too late?");
  await replyButton(page).click();
  await expect(page.locator(".px-composer__err[role=alert]")).toHaveText(
    "That thread is resolved.",
  );
  await expect(reply(page)).toHaveValue("Too late?");
  await expect(page.getByRole("article", { name: "You, now" })).toHaveCount(0);
  w.apply(ID, { kind: "resolve-thread", thread: YOURS, note: null });
  fake.emit({ ...event(ID, "thread-state"), id: { item: ID, key: "live-r", group: 0 } });
  const t = opened(page, "Which database should we use?");
  await expect(t.getByRole("button", { name: "Reopen" })).toBeVisible();
  await expect(reply(page)).toHaveCount(0);
  await t.getByRole("button", { name: "Reopen" }).click();
  await expect(reply(page)).toHaveValue("Too late?");
  await compose(page, "Too late? Reopening.");
  await expect(replyButton(page)).toBeEnabled();
  await reply(page).fill("");
  await page.getByRole("link", { name: "Overview" }).click();
  await expect(page).toHaveURL(`/items/${ID}`);
});

test("a file dragged onto the reply box drops into the upload flow, stub and editor (F6); its image view outlives a remount of the composer", async ({
  fake,
  page,
}) => {
  world(fake);
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  const drop = (name: string) =>
    reply(page).evaluate(
      (el, f) => {
        const dt = new DataTransfer();
        dt.items.add(new File([new Uint8Array(f.bytes)], f.name, { type: "image/png" }));
        const init = { dataTransfer: dt, bubbles: true, cancelable: true };
        el.dispatchEvent(new DragEvent("dragenter", init));
        const over = new DragEvent("dragover", init);
        el.dispatchEvent(over);
        const fired = el.dispatchEvent(new DragEvent("drop", init));
        return { over: over.defaultPrevented, drop: !fired };
      },
      { name, bytes: [...PNG] },
    );
  expect(await drop("one.png"), "the stub cancels dragover and takes the drop").toEqual({
    over: true,
    drop: true,
  });
  await expect(page.locator(".px-ed")).toBeVisible();
  await expect(page.locator(".px-upload")).toContainText("one.png");
  expect(await drop("two.png"), "the editor cancels dragover and takes the drop").toEqual({
    over: true,
    drop: true,
  });
  await expect(page.locator(".px-upload")).toHaveCount(2);
  await expect(reply(page)).toHaveValue("");
  await page.getByRole("button", { name: "one.png" }).click();
  await expect(page.getByRole("dialog", { name: "one.png" })).toContainText("1 of 2");
  // Crossing 640 px remounts the thread and its composer, which frees its thumbnails' URLs.
  const wide = (page.viewportSize()?.width ?? 0) >= 640;
  await page.setViewportSize({ width: wide ? 393 : 1280, height: 900 });
  await expect(page.locator(wide ? ".px-mhead" : ".px-topbar")).toBeVisible();
  await page.getByRole("button", { name: "Next image" }).click();
  const two = page.getByRole("dialog", { name: "two.png" });
  await expect
    .poll(() =>
      two
        .getByRole("button", { name: "Zoom image" })
        .evaluate((i) => (i as HTMLImageElement).naturalWidth),
    )
    .toBe(1);
  await page.keyboard.press("Escape");
  await expect(two).toHaveCount(0);
});

test("a lost-response Post then Retry opens one thread; the card is locked meanwhile (F2, F3)", async ({
  fake,
  page,
}) => {
  const w = world(fake);
  // The daemon applies the post but the response is lost; a resend of the key replays it.
  let first: CommandReply | null = null;
  let losing = true;
  fake.onCommand((id, b) => {
    if ((b as CommandKind).kind !== "open-thread") return w.apply(id, b);
    first ??= w.apply(id, b);
    return losing ? "destroy" : first;
  });
  await signIn(page, fake, `${BASE}?thread=new`);
  const msg = page.getByLabel("Message", { exact: true });
  await expect(page.locator(".px-ed")).toBeVisible();
  await msg.fill("foo");
  await page.getByRole("button", { name: "Post", exact: true }).click();
  const card = page.getByRole("region", { name: "New thread" });
  await expect(card.locator('[role="status"][aria-live="polite"]')).toHaveText("Couldn't send.");
  await expect(msg).toHaveAttribute("readonly", "");
  await expect(card.getByRole("checkbox")).toBeDisabled();
  losing = false;
  await card.getByRole("button", { name: "Retry" }).click();
  await expect(page).toHaveURL(/\?thread=th_\d{10}$/);
  const opens = fake.mutations().filter((m) => (m.body as { kind: string }).kind === "open-thread");
  expect(new Set(opens.map((m) => m.key)).size, "every send of one post uses one key").toBe(1);
  expect(w.view().threads).toHaveLength(THREADS.length + 1);
});

test("a live post appends without losing the draft", async ({ fake, page }) => {
  const w = world(fake);
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  await compose(page, "Half typed");
  await expect.poll(() => fake.streams()).toBe(1);
  w.add(YOURS, AGENT, "One more thing.");
  fake.emit({ ...event(ID, "thread-post"), id: { item: ID, key: "live-1", group: 0 } });
  const t = opened(page, "Which database should we use?");
  await expect(t.getByRole("article")).toHaveCount(3);
  await expect(t.getByRole("article").last()).toContainText("One more thing.");
  await expect(t.getByRole("status").filter({ hasText: "New post from" })).toHaveText(
    "New post from claude · opus",
  );
  await expect(reply(page)).toHaveValue("Half typed");
});

test("?thread= survives reload and back", async ({ fake, page, isMobile }) => {
  world(fake);
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  await expect(opened(page, "Which database should we use?")).toBeVisible();
  if (isMobile) await page.goto(`${BASE}?thread=${AGENTS}`);
  else
    await list(page)
      .getByRole("link", { name: /Ready for review/ })
      .click();
  await expect(page).toHaveURL(`${BASE}?thread=${AGENTS}`);
  await page.reload();
  await expect(opened(page, "Ready for review?")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(`${BASE}?thread=${YOURS}`);
  await expect(opened(page, "Which database should we use?")).toBeVisible();
});

test("an unknown ?thread= falls back to the list", async ({ fake, page }) => {
  world(fake);
  await signIn(page, fake, `${BASE}?thread=th_0000009999`);
  await expect(page).toHaveURL(BASE);
  await expect(list(page)).toBeVisible();
});

test("other login: read-only banner, no New thread, Resolve or editor", async ({ fake, page }) => {
  world(fake, { writable: false });
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  await expect(
    page.getByText("This item is on another login's board. It can't be changed here."),
  ).toBeVisible();
  await expect(page.getByRole("link", { name: "New thread" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Resolve" })).toHaveCount(0);
  await expect(reply(page)).toHaveAttribute("readonly", "");
});

test("offline disables Reply with a hint, keeps the draft and sends nothing on reconnect", async ({
  fake,
  page,
}) => {
  world(fake);
  await signIn(page, fake, `${BASE}?thread=${YOURS}`);
  await compose(page, "Typed offline");
  await expect(replyButton(page)).toBeEnabled();
  fake.down(true);
  await expect(replyButton(page)).toBeDisabled();
  await expect(page.getByText("Reconnect to send.").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Resolve" })).toBeDisabled();
  fake.down(false);
  await expect(replyButton(page)).toBeEnabled({ timeout: 15_000 });
  await expect(reply(page)).toHaveValue("Typed offline");
  expect(replies(fake)).toEqual([]);
});

test("a post bodyHtml with script and handler payload stays inert", async ({
  fake,
  page,
  allowed,
}) => {
  // The blocked onerror handler is the one expected violation (event and browser report).
  allowed.push(/^CSP violation: script-src-attr|inline event handler violates/);
  world(fake, {
    threads: [
      thread({
        id: YOURS,
        posts: [{ ...p("po_0000000001", AGENT, T0, "x"), bodyHtml: `<p>Hi</p>${renderPayload}` }],
      }),
    ],
    flags: [],
  });
  const url = `${BASE}?thread=${YOURS}`;
  await signIn(page, fake, url);
  const t = opened(page, "Hi");
  await expect(t.locator(".px-md img")).toBeAttached();
  await expect.poll(() => page.evaluate(() => "__px" in window)).toBe(false);
  expect(await page.evaluate(() => (window as { __px?: number }).__px)).toBeUndefined();
  await expect(page).toHaveURL(url);
});

test.describe("api-switch-2 titles (R1)", () => {
  test("new thread with a title shows it in the list and header", async ({ fake, page }) => {
    world(fake);
    await signIn(page, fake, `${BASE}?thread=new`);
    await expect(page.locator(".px-ed")).toBeVisible();
    await page.getByLabel("Title", { exact: true }).fill("  Ship plan  ");
    await page.getByLabel("Message", { exact: true }).fill("Should we ship on Friday?");
    await page.getByRole("button", { name: "Post", exact: true }).click();
    await expect(page).toHaveURL(/\?thread=th_\d{10}$/);
    await expect(
      opened(page, "Ship plan").getByRole("heading", { name: "Ship plan" }),
    ).toBeVisible();
    const opens = fake
      .mutations()
      .filter((m) => (m.body as { kind: string }).kind === "open-thread");
    expect(opens.map((m) => (m.body as { title?: string }).title)).toEqual(["Ship plan"]);
    await page.goto(BASE);
    await expect(list(page).getByRole("link", { name: /^Ship plan/ })).toBeVisible();
  });

  test("title refusal under Title", async ({ fake, page, allowed }) => {
    allowed.push(status(422));
    world(fake);
    fake.onCommand(() => ({
      status: 422,
      body: {
        kind: "rule",
        detail: { rule: { text: { shape: { field: "title" } } } },
        message: "title",
      },
    }));
    await signIn(page, fake, `${BASE}?thread=new`);
    await expect(page.locator(".px-ed")).toBeVisible();
    const title = page.getByLabel("Title", { exact: true });
    await title.fill("Bad title");
    await page.getByLabel("Message", { exact: true }).fill("Body stays");
    await page.getByRole("button", { name: "Post", exact: true }).click();
    await expect(title).toHaveAccessibleDescription("Title is not valid.");
    await expect(title).toHaveAttribute("aria-invalid", "true");
    await expect(title).toHaveValue("Bad title");
    await expect(page.getByLabel("Message", { exact: true })).toHaveValue("Body stays");
    await expect(page).toHaveURL(`${BASE}?thread=new`);
  });
});

test.describe("api-switch-2 unread (R2)", () => {
  const UBASE = `/items/${UNREAD}/threads`;
  const [T1, T2] = unread.threads;
  const T1_TITLE = "Retry budget for flaky CI";
  const dot = (page: Page) => page.locator(".px-tlist__unread");
  const lit = (page: Page) => page.locator(".px-post--unread");
  const back = async (page: Page, isMobile: boolean) => {
    if (isMobile) await page.locator(".px-threads__back").click();
  };
  const settle = (page: Page) =>
    page.evaluate(() => new Promise((r) => requestAnimationFrame(() => setTimeout(r, 200))));

  test("unread thread marked read on open", async ({ fake, page, isMobile }) => {
    await signIn(page, fake, UBASE);
    await expect(dot(page)).toHaveCount(1);
    await expect(list(page).getByRole("link", { name: /Unread/ })).toHaveCount(1);
    expect(fake.markReads(), "listing never marks").toEqual([]);
    const release = fake.hold(`/api/items/${UNREAD}/threads/`);
    const sent = page.waitForRequest((r) => r.url().endsWith(`/threads/${T1.id}/read`));
    await list(page)
      .getByRole("link", { name: new RegExp(`^${T1_TITLE}`) })
      .click();
    await sent;
    await expect(opened(page, T1_TITLE)).toBeVisible();
    await expect(lit(page)).toHaveCount(2);
    if (!isMobile) await expect(dot(page), "no optimistic state").toHaveCount(1);
    release();
    await expect
      .poll(() => fake.markReads())
      .toEqual([{ item: UNREAD, thread: T1.id, upTo: "po_00e0ad0003" }]);
    if (!isMobile) await expect(dot(page)).toHaveCount(0);
    await expect(lit(page), "held until another thread opens").toHaveCount(2);
    await back(page, isMobile);
    await expect(dot(page)).toHaveCount(0);
    await list(page)
      .getByRole("link", { name: /^Fixture post/ })
      .click();
    await expect(lit(page)).toHaveCount(0);
    await back(page, isMobile);
    await list(page)
      .getByRole("link", { name: new RegExp(`^${T1_TITLE}`) })
      .click();
    await expect(opened(page, T1_TITLE).getByRole("article")).toHaveCount(3);
    await expect(lit(page)).toHaveCount(0);
    await settle(page);
    expect(fake.markReads().map((m) => m.thread)).toEqual([T1.id]);
    expect(T2.unread).toBe(false);
  });

  test("mark-read failure keeps markers", async ({ fake, page, isMobile, allowed }) => {
    allowed.push(status(503));
    fake.onMarkRead(() => ({
      status: 503,
      body: { kind: "unavailable", detail: {}, message: "down" },
    }));
    await signIn(page, fake, `${UBASE}?thread=${T1.id}`);
    await expect.poll(() => fake.markReads().length).toBe(1);
    await expect(lit(page)).toHaveCount(2);
    await settle(page);
    expect(fake.markReads(), "no retry loop").toHaveLength(1);
    await expect(page.getByRole("alert")).toHaveCount(0);
    await expect(page.locator(".px-toast")).toHaveCount(0);
    await back(page, isMobile);
    await expect(dot(page)).toHaveCount(1);
  });

  test("post arriving in a background tab is marked read on return", async ({ fake, page }) => {
    await signIn(page, fake, `${UBASE}?thread=${T1.id}`);
    await expect.poll(() => fake.markReads().length).toBe(1);
    await expect.poll(() => fake.streams()).toBe(1);
    const vis = (state: string) =>
      page.evaluate((s) => {
        Object.defineProperty(document, "visibilityState", { configurable: true, get: () => s });
        document.dispatchEvent(new Event("visibilitychange"));
      }, state);
    await vis("hidden");
    const late = post({
      id: "po_00e0ad0009",
      author: T1.posts[1].author,
      at: Date.now(),
      unread: true,
    });
    fake.setItem({
      ...unread,
      threads: unread.threads.map((x) =>
        x.id === T1.id ? { ...x, unread: true, posts: [...x.posts, late] } : x,
      ),
    });
    fake.emit({ ...event(UNREAD, "thread-post"), id: { item: UNREAD, key: "bg-1", group: 0 } });
    await expect(opened(page, T1_TITLE).getByRole("article")).toHaveCount(4);
    await settle(page);
    expect(fake.markReads(), "nothing while hidden").toHaveLength(1);
    await vis("visible");
    await expect
      .poll(() => fake.markReads().map((m) => m.upTo))
      .toEqual(["po_00e0ad0003", "po_00e0ad0009"]);
  });

  test("agent viewer fixture (no unread) sends nothing", async ({ fake, page }) => {
    fake.setItem(unreadAgent);
    await signIn(page, fake, `${UBASE}?thread=${T1.id}`);
    await expect(opened(page, T1_TITLE).getByRole("article")).toHaveCount(3);
    await expect(lit(page)).toHaveCount(0);
    await expect(dot(page)).toHaveCount(0);
    await settle(page);
    expect(fake.markReads()).toEqual([]);
  });
});
