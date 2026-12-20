import type { Page } from "@playwright/test";
import { LISTEN_REFUSALS, listenRefusal, listenView, notTailscaleEntry } from "./fake/fixtures";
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

const WARNING =
  "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session.";
const ALLOW = "Allow unencrypted connections on this address";
const NOT_TAILSCALE =
  "Not on Tailscale now. To use it on this network, remove it and add it again with unencrypted connections allowed.";

const card = (page: Page) => page.getByRole("region", { name: "Network access", exact: true });
const addBtn = (page: Page) => card(page).getByRole("button", { name: "Add address", exact: true });
const posts = (fake: Fake) =>
  fake.mutations().filter((m) => m.path.startsWith("/api/settings/listen"));

async function open(page: Page, fake: Fake) {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/settings");
  await expect(card(page)).toContainText("127.0.0.1:4417");
}
async function form(page: Page) {
  await card(page).getByRole("button", { name: "Add an address", exact: true }).click();
}
async function choose(page: Page, label: string) {
  await card(page).getByRole("button", { name: "Address", exact: true }).click();
  await page.getByRole("menuitemradio", { name: label, exact: true }).click();
}
async function custom(page: Page, addr: string) {
  await choose(page, "Custom address");
  await card(page).getByRole("textbox", { name: "Custom address" }).fill(addr);
}

test("add from the picker: Tailscale, no warning (R6.2, R6.3)", async ({ fake, page }) => {
  await open(page, fake);
  await form(page);
  await expect(card(page)).toContainText("Always on");
  await expect(addBtn(page)).toBeDisabled();
  await expect(card(page)).toContainText("Pick or type an address");
  await card(page).getByRole("button", { name: "Address", exact: true }).click();
  const menuItem = page.getByRole("menuitemradio", {
    name: "utun4 Tailscale — 100.101.102.103",
    exact: true,
  });
  await expect(menuItem).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menuItem).toHaveCount(0);
  await expect(addBtn(page)).toBeVisible();
  await choose(page, "utun4 Tailscale — 100.101.102.103");
  await expect(card(page)).not.toContainText(WARNING);
  await expect(card(page).getByText(ALLOW)).toHaveCount(0);
  await addBtn(page).click();
  await expect(card(page)).toContainText("utun4 Tailscale");
  await expect(card(page)).toContainText("100.101.102.103:4417");
  await expect(card(page)).not.toContainText("Not encrypted");
  expect(posts(fake).map((m) => [m.method, m.body])).toEqual([
    ["POST", { addr: "100.101.102.103", allowUnencrypted: false }],
  ]);
});

test("custom LAN address: warning, Add disabled until ticked, absent state, remove (R6.3, R6.5, R6.8)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await form(page);
  await custom(page, "192.168.1.77");
  await expect(card(page)).toContainText(WARNING);
  await expect(addBtn(page)).toBeDisabled();
  await expect(card(page)).toContainText("Tick the box to allow unencrypted connections");
  await card(page).getByText(ALLOW).click();
  await expect(addBtn(page)).toBeEnabled();
  await addBtn(page).click();
  await expect(card(page)).toContainText("192.168.1.77:4417");
  await expect(card(page)).toContainText("No network on this computer has this address now");
  await expect(card(page)).toContainText("Not encrypted");
  await expect(card(page).getByRole("button", { name: "Pair a device" })).toHaveCount(0);
  await expect(card(page).getByRole("button", { name: "Add an address" })).toBeFocused();
  await card(page).getByRole("button", { name: "Remove 192.168.1.77" }).click();
  const question = page.getByRole("dialog", { name: "Remove 192.168.1.77?" });
  await expect(question).toContainText("Devices that use this address lose the connection.");
  await question.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(question).toHaveCount(0);
  await expect(card(page).getByRole("button", { name: "Remove 192.168.1.77" })).toBeFocused();
  expect(posts(fake).map((m) => m.method)).toEqual(["POST"]);
  await card(page).getByRole("button", { name: "Remove 192.168.1.77" }).click();
  await question.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(card(page)).not.toContainText("192.168.1.77:4417");
  await expect(card(page).getByRole("button", { name: "Add an address" })).toBeFocused();
  expect(posts(fake).map((m) => m.method)).toEqual(["POST", "DELETE"]);
});

test("CGNAT candidate and a typed range address that is not a candidate warn (RL15)", async ({
  fake,
  page,
}) => {
  await open(page, fake);
  await form(page);
  await choose(page, "en5 — 100.100.1.2");
  await expect(card(page)).toContainText(WARNING);
  await expect(addBtn(page)).toBeDisabled();
  await card(page).getByText(ALLOW).click();
  await addBtn(page).click();
  await expect(card(page)).toContainText("100.100.1.2:4417");
  await expect(card(page)).toContainText("Not encrypted");
  await form(page);
  await custom(page, "100.101.102.104");
  await expect(card(page)).toContainText(WARNING);
  await expect(addBtn(page)).toBeDisabled();
  await card(page).getByRole("textbox", { name: "Custom address" }).fill("100.101.102.103");
  await expect(card(page)).not.toContainText(WARNING);
  expect(posts(fake).map((m) => [m.method, m.body])).toEqual([
    ["POST", { addr: "100.100.1.2", allowUnencrypted: true }],
  ]);
});

test.describe(() => {
  test.use({ allowed: [/status of 409 /] });
  test("refusal shows inline next to the input (R6.4)", async ({ fake, page }) => {
    fake.onListen((m) => (m === "POST" ? listenRefusal("too-many") : undefined));
    await open(page, fake);
    await form(page);
    await choose(page, "utun4 Tailscale — 100.101.102.103");
    await addBtn(page).click();
    await expect(card(page).getByRole("alert")).toHaveText(LISTEN_REFUSALS["too-many"][1]);
  });
});

test("pair a device shows the link and QR (R6.6)", async ({ fake, page }) => {
  await open(page, fake);
  await form(page);
  await choose(page, "utun4 Tailscale — 100.101.102.103");
  await addBtn(page).click();
  await card(page).getByRole("button", { name: "Pair a device" }).click();
  await expect(card(page).locator(".px-code")).toHaveText(
    /^http:\/\/100\.101\.102\.103:4417\/open#t=[0-9a-f]+$/,
  );
  await expect(card(page).getByRole("img", { name: "QR code for the pairing link" })).toBeVisible();
  await expect(card(page)).toContainText("Works once, for 60 seconds");
  const first = await card(page).locator(".px-code").textContent();
  await card(page).getByRole("button", { name: "New link" }).click();
  await expect(card(page).locator(".px-code")).not.toHaveText(first ?? "");
});

test("read-only card when desk is false (R6.7)", async ({ fake, page }) => {
  fake.onListen((m) =>
    m === "GET"
      ? {
          status: 200,
          body: {
            ...listenView(),
            desk: false,
            addrs: [
              {
                addr: "100.101.102.103",
                url: "http://100.101.102.103:4417",
                iface: "utun4 Tailscale",
                tailscale: true,
                allowUnencrypted: false,
                state: "serving",
              },
            ],
          },
        }
      : undefined,
  );
  await open(page, fake);
  await expect(card(page)).toContainText("Computer running Pernix");
  await expect(card(page)).toContainText("utun4 Tailscale");
  await expect(card(page)).toContainText("100.101.102.103:4417");
  await expect(card(page)).toContainText("Change this on the computer running Pernix.");
  await expect(card(page).getByRole("button")).toHaveCount(0);
});

test("not-tailscale entry: state text, no pair control (RL15, R6.5)", async ({ fake, page }) => {
  fake.onListen((m) =>
    m === "GET"
      ? { status: 200, body: { ...listenView(), addrs: [notTailscaleEntry] } }
      : undefined,
  );
  await open(page, fake);
  await expect(card(page)).toContainText("en0");
  await expect(card(page)).toContainText("100.101.102.103:4417");
  await expect(card(page)).toContainText(NOT_TAILSCALE);
  await expect(card(page)).not.toContainText("Not encrypted");
  await expect(card(page).getByRole("button", { name: "Remove 100.101.102.103" })).toBeVisible();
  await expect(card(page).getByRole("button", { name: "Pair a device" })).toHaveCount(0);
});
