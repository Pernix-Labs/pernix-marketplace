import AxeBuilder from "@axe-core/playwright";
import type { Locator, Page } from "@playwright/test";
import {
  ASSIGN,
  boardOf,
  charterView,
  contextView,
  dagCapped,
  EXPERTS,
  itemExperts,
  itemFor,
  PROJECT_KEY,
  prGranted,
  projectRow,
  projectView,
  rulingView,
  SPEC,
  SYS_NOW,
  spec,
  systemFields,
  systemFootprint,
  systemSample,
  WAIT_SETS,
  WAITS,
  withProjects,
} from "./fake/fixtures";
import type { Fake } from "./fake/server";
import { choose } from "./menu";
import { expect, test } from "./test";

const ID = "it_0123456789";
const PAGES: [string, string][] = [
  ["/board", "Board"],
  [`/items/${ID}`, `Fixture ${ID}`],
  [`/items/${ID}/history`, `Fixture ${ID}`],
  [`/items/${ID}/threads`, `Fixture ${ID}`],
  [`/items/${ID}/docs`, `Fixture ${ID}`],
  [`/items/${ID}/reports`, `Fixture ${ID}`],
  [`/items/${ID}/assignments`, `Fixture ${ID}`],
  [`/items/${ID}/attachments/at_0123456789`, `Fixture ${ID}`],
  ["/items/new", "New item"],
  [`/items/${ID}/edit`, `Edit ${ID}`],
  ["/needs-you", "Needs you"],
  ["/projects", "Projects"],
  ["/projects/orca-1", "pernix-e2e-sandbox"],
  ["/projects/nope", "Project"],
  ["/system", "pernixd"],
  ["/settings", "Settings"],
];
const MOBILE_PAGES = new Set(["/board", `/items/${ID}`]);

// A10: dark checks only contrast, the other rules do not depend on the colour scheme.
async function scan(page: Page, path: string, scheme: "light" | "dark") {
  // Lazy tabs and panels mark loading with aria-busy, so scan only the settled page.
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  await expect(page.getByText("Loading items")).toHaveCount(0);
  // The form button fades in when the live stream makes the item writable, so the fade must start before the poll below.
  if (path === "/items/new" || path.endsWith("/edit"))
    await expect(page.getByRole("button", { name: /^(Create item|Save changes)$/ })).toBeEnabled();
  // A fade mixes old and new colours, so wait until no finite transition or animation runs; spinners loop forever.
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document
            .getAnimations()
            .filter(
              (a) => a.playState === "running" && a.effect?.getTiming().iterations !== Infinity,
            ).length,
      ),
    )
    .toBe(0);
  const axe = new AxeBuilder({ page });
  const { violations } = await (scheme === "light"
    ? axe.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    : axe.withRules(["color-contrast"])
  ).analyze();
  const found = violations.map((v) => ({
    id: v.id,
    nodes: v.nodes.map((n) => `${n.target.join(" ")} ${n.html} :: ${n.failureSummary ?? ""}`),
  }));
  expect(found, path).toEqual([]);
}

const signIn = async (page: Page, fake: Fake, path: string) => {
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto(path);
};

for (const scheme of ["light", "dark"] as const) {
  for (const [path, heading] of PAGES) {
    test(`axe: ${path} ${scheme} has no WCAG 2.1 A/AA violations`, async ({
      fake,
      page,
      isMobile,
    }) => {
      test.skip(isMobile && !MOBILE_PAGES.has(path), "same screen as desktop (A10)");
      await page.emulateMedia({ colorScheme: scheme });
      if (path.startsWith("/projects")) fake.setSystem(withProjects());
      await signIn(page, fake, path);
      await expect(page.locator("main h1")).toHaveText(heading);
      await scan(page, path, scheme);
    });
  }

  test(`axe: message dialog ${scheme}`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "same screen as desktop (A10)");
    fake.setMessages({ foreman: "none" });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/board");
    await page.getByRole("banner").getByRole("button", { name: "New item" }).click();
    const dialog = page.getByRole("dialog", { name: "New item" });
    await expect(dialog.getByRole("link", { name: "Start a foreman" })).toBeVisible();
    await scan(page, "message dialog", scheme);
  });

  test(`axe: role agent dialog ${scheme}`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "same screen as desktop (A10)");
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/settings");
    await page.getByRole("button", { name: "Change Architect agent" }).click();
    await expect(page.locator('[data-field="agent"] button.px-select')).toBeVisible();
    await scan(page, "role agent dialog", scheme);
  });

  test(`axe: item Experts panel and Assign dialog ${scheme}`, async ({ fake, page }) => {
    fake.setItem(itemFor("in-progress", { id: EXPERTS, title: "Cache the board query" }));
    const v = itemExperts();
    fake.setItemExperts(EXPERTS, {
      ...v,
      assigned: [{ ...v.assigned[0], required: true }, ...v.assigned.slice(1)],
    });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${EXPERTS}`);
    const panel = page.getByRole("region", { name: "Experts", exact: true });
    await expect(panel.locator("[data-suggested]")).toBeVisible();
    await expect(panel.locator(".px-ex__tag")).toHaveText("Required");
    await scan(page, "item Experts panel", scheme);
    await panel.locator("[data-suggested] button", { hasText: "Assign" }).click();
    await expect(page.getByRole("dialog", { name: "Assign an expert" })).toBeVisible();
    await scan(page, "item Experts Assign dialog", scheme);
  });

  test(`axe: item with two waits ${scheme}`, async ({ fake, page }) => {
    fake.setItem(
      itemFor("in-progress", { id: WAITS.two, title: "Show waits on the item", ...WAIT_SETS.two }),
    );
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${WAITS.two}`);
    await expect(page.locator("main h1")).toHaveText("Show waits on the item");
    await expect(
      page.getByRole("status").filter({ hasText: "2 agents wait for you" }),
    ).toBeVisible();
    await scan(page, "item with two waits", scheme);
  });

  test(`axe: more chips open on a phone ${scheme}`, async ({ fake, page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ colorScheme: scheme });
    fake.setItem(
      itemFor("in-progress", {
        id: ID,
        flags: [
          { kind: "attention", reason: "dispatch-failed", raisedAt: SYS_NOW },
          { kind: "waiting-human", reason: { "thread-turn": "th_0123456789" }, raisedAt: SYS_NOW },
          { kind: "waiting-foreman", reason: "asked", raisedAt: SYS_NOW },
          { kind: "paused", reason: "paused", raisedAt: SYS_NOW },
        ],
      }),
    );
    const path = `/items/${ID}`;
    await signIn(page, fake, path);
    await page.getByRole("button", { name: /^\d+ More chips$/ }).click();
    await expect(page.getByRole("dialog", { name: "More chips" })).toBeVisible();
    await scan(page, path, scheme);
  });
  test(`axe: missing expert note on the item page and in the approve dialog ${scheme}`, async ({
    fake,
    page,
  }) => {
    fake.setItem(spec);
    const v = itemExperts();
    fake.setItemExperts(SPEC, {
      ...v,
      assigned: [{ ...v.assigned[0], required: true }, ...v.assigned.slice(1)],
    });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await expect(page.getByText("No answer from PostgreSQL DBA yet.")).toBeVisible();
    await scan(page, "item page with missing expert note", scheme);
    await page
      .getByRole("navigation", { name: "Item" })
      .getByRole("link", { name: "Docs", exact: true })
      .click();
    await page.getByRole("button", { name: "Approve", exact: true }).click();
    await expect(page.getByRole("dialog", { name: "Approve design?" })).toBeVisible();
    await scan(page, "approve dialog with missing expert note", scheme);
  });

  test(`axe: Spec item Auto Merge menu open ${scheme}`, async ({ fake, page, isMobile }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await page.getByRole("button", { name: "Default (Off)" }).click();
    await expect(
      isMobile
        ? page.getByRole("dialog", { name: "Auto Merge" })
        : page.getByRole("menu", { name: "Auto Merge" }),
    ).toBeVisible();
    await scan(page, `/items/${SPEC}`, scheme);
  });
  test(`axe: Spec item Auto Merge read-only ${scheme}`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "same screen as desktop (A10)");
    fake.setItem({ ...spec, writable: false });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await expect(page.getByText("Use default (currently Off)")).toBeVisible();
    await scan(page, `/items/${SPEC}`, scheme);
  });
  test(`axe: create form Auto Merge group ${scheme}`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "same screen as desktop (A10)");
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/items/new");
    await page.getByRole("radio", { name: "Spec" }).check();
    await expect(page.getByRole("radio", { name: "Use default (currently Off)" })).toBeChecked();
    await scan(page, "/items/new", scheme);
  });
  for (const fp of ["normal", "slowed", "restored"] as const)
    test(`axe: System footprint footer ${fp} ${scheme}`, async ({ fake, page, isMobile }) => {
      test.skip(isMobile, "same screen as desktop (A10)");
      fake.setSystem(systemFootprint(fp));
      await page.clock.setFixedTime(SYS_NOW);
      await page.emulateMedia({ colorScheme: scheme });
      await signIn(page, fake, "/system");
      await expect(page.getByRole("region", { name: "Footprint", exact: true })).toBeVisible();
      await scan(page, "/system", scheme);
    });
  const approveRow = (page: Page) =>
    page.locator(".px-kv").filter({ has: page.locator("dt", { hasText: /^Auto Approve$/ }) });
  test(`axe: Spec item Auto Approve menu open ${scheme}`, async ({ fake, page, isMobile }) => {
    fake.setItem({ ...spec, autoApproveSetting: { own: null, default: true } });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await approveRow(page).getByRole("button", { name: "Default (On)" }).click();
    await expect(
      isMobile
        ? page.getByRole("dialog", { name: "Auto Approve" })
        : page.getByRole("menu", { name: "Auto Approve" }),
    ).toBeVisible();
    await scan(page, `/items/${SPEC}`, scheme);
  });
  test(`axe: Spec item Auto Approve read-only ${scheme}`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "same screen as desktop (A10)");
    fake.setItem({ ...spec, writable: false, autoApproveSetting: { own: null, default: true } });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}`);
    await expect(approveRow(page)).toContainText("Use default (currently On)");
    await expect(approveRow(page).getByRole("button")).toHaveCount(0);
    await scan(page, `/items/${SPEC}`, scheme);
  });
  test(`axe: create form Auto Approve group ${scheme}`, async ({ fake, page, isMobile }) => {
    test.skip(isMobile, "same screen as desktop (A10)");
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/items/new");
    await page.getByRole("radio", { name: "Spec" }).check();
    const group = page.getByRole("radiogroup", { name: "Auto Approve" });
    await expect(group.getByRole("radio", { name: "Use default (currently On)" })).toBeChecked();
    await scan(page, "/items/new", scheme);
    await group.getByRole("radio", { name: "Choose documents" }).check();
    await expect(page.locator('[data-field="autoApprove"] .px-token')).toHaveCount(4);
    await scan(page, "/items/new", scheme);
  });
}

for (const scheme of ["light", "dark"] as const) {
  test(`axe: Settings Network access with entries, warning and pair panel open ${scheme} (R6.9)`, async ({
    fake,
    page,
    isMobile,
  }) => {
    if (isMobile) await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/settings");
    const net = page.getByRole("region", { name: "Network access", exact: true });
    const choose = async (label: string) => {
      await net.getByRole("button", { name: "Address", exact: true }).click();
      await page.getByRole("menuitemradio", { name: label, exact: true }).click();
    };
    await net.getByRole("button", { name: "Add an address", exact: true }).click();
    await choose("utun4 Tailscale — 100.101.102.103");
    await net.getByRole("button", { name: "Add address", exact: true }).click();
    await net.getByRole("button", { name: "Pair a device" }).click();
    await expect(net.getByRole("img", { name: "QR code for the pairing link" })).toBeVisible();
    await net.getByRole("button", { name: "Add an address", exact: true }).click();
    await choose("en0 — 192.168.1.20");
    await expect(net.getByText("Allow unencrypted connections on this address")).toBeVisible();
    await scan(page, "/settings", scheme);
  });
}

const NAME = projectRow.name;
const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const charter = (page: Page) => region(page, "Charter");
const mobileTab = (page: Page, name: RegExp) =>
  page.getByRole("navigation", { name: "Project data" }).getByRole("link", { name });

async function project(page: Page, fake: Fake, tab?: string) {
  fake.setBoard(boardOf(4));
  fake.setSystem(systemSample);
  await page.clock.setFixedTime(SYS_NOW);
  await signIn(page, fake, `/projects/${PROJECT_KEY}${tab ? `?t=${tab}` : ""}`);
  await expect(page.locator(".px-conn--connected")).toBeVisible();
  await expect(page.locator(".px-proj__meta").first()).toBeVisible();
}
async function editCharter(page: Page, fake: Fake) {
  await project(page, fake);
  await charter(page).getByRole("button", { name: "Edit charter" }).click();
  await expect(charter(page).getByRole("textbox", { name: "Charter" })).toBeFocused();
}
async function ask(page: Page, button: Locator, dialog: string) {
  await button.click();
  await expect(page.getByRole("dialog", { name: dialog })).toBeVisible();
}
const rowButton = (page: Page, card: string, text: string, name: string) =>
  region(page, card).locator("li").filter({ hasText: text }).getByRole("button", { name });
const loser = (n: number) =>
  charterView(n, { rev: `pe_l${n.toString(16).padStart(9, "0")}`, html: `<p>Lost ${n}</p>` });

type State = {
  name: string;
  mobileOnly?: boolean;
  setup: (page: Page, fake: Fake, isMobile: boolean) => Promise<void>;
};
// R11.2: every W5 screen and state, scanned after its setup settles.
const W5_STATES: State[] = [
  {
    name: "charter view",
    setup: async (page, fake) => {
      await project(page, fake);
      await expect(charter(page)).toContainText("Version 1");
    },
  },
  {
    name: "charter empty",
    setup: async (page, fake) => {
      fake.setProject(NAME, projectView({ charter: undefined }));
      await project(page, fake);
      await expect(charter(page)).toContainText("No charter yet");
    },
  },
  { name: "editor", setup: editCharter },
  {
    name: "editor with conflict",
    setup: async (page, fake) => {
      fake.setProject(NAME, projectView({ charter: charterView(3), conflicts: [loser(1)] }));
      await editCharter(page, fake);
      await expect(region(page, "Versions saved elsewhere").locator("article")).toHaveCount(1);
    },
  },
  {
    name: "new-conflict guard",
    setup: async (page, fake) => {
      fake.setProject(NAME, projectView({ charter: charterView(3), conflicts: [loser(1)] }));
      await editCharter(page, fake);
      await charter(page).getByRole("textbox", { name: "Charter" }).fill("My draft");
      fake.addConflict(NAME, loser(2));
      await expect(charter(page).getByRole("alert")).toContainText(
        "Another version was saved while you were editing.",
      );
    },
  },
  {
    name: "rulings",
    setup: async (page, fake) => {
      fake.setProject(NAME, projectView({ rulings: [rulingView(1), rulingView(2)] }));
      await project(page, fake, "rulings");
      await expect(region(page, "Standing rulings").locator("blockquote")).toHaveCount(2);
    },
  },
  {
    name: "add ruling",
    setup: async (page, fake) => {
      await project(page, fake, "rulings");
      await ask(page, page.getByRole("button", { name: "Add ruling" }), "Add a standing ruling");
    },
  },
  {
    name: "retire confirm",
    setup: async (page, fake) => {
      await project(page, fake, "rulings");
      await ask(
        page,
        rowButton(page, "Standing rulings", "Ruling 1", "Retire"),
        "Retire this ruling?",
      );
    },
  },
  {
    name: "context",
    setup: async (page, fake) => {
      const context = [
        contextView(1),
        contextView(2, { path: undefined, link: "https://example.com/spec" }),
      ];
      fake.setProject(NAME, projectView({ context }));
      await project(page, fake, "context");
      await expect(region(page, "Context").locator("li")).toHaveCount(2);
    },
  },
  {
    name: "add context",
    setup: async (page, fake) => {
      await project(page, fake, "context");
      await ask(page, page.getByRole("button", { name: "Add context" }), "Add context");
    },
  },
  {
    name: "remove confirm",
    setup: async (page, fake) => {
      await project(page, fake, "context");
      await ask(page, rowButton(page, "Context", "Context 1", "Remove"), "Remove this context?");
    },
  },
  {
    name: "history",
    setup: async (page, fake, isMobile) => {
      await project(page, fake);
      await (isMobile
        ? mobileTab(page, /^History/)
        : page.getByRole("button", { name: "History", exact: true })
      ).click();
      await expect(region(page, "History").locator(".px-proj__event")).toHaveCount(3);
    },
  },
  {
    name: "mobile tabs: rulings",
    mobileOnly: true,
    setup: async (page, fake) => {
      await project(page, fake);
      await mobileTab(page, /^Rulings/).click();
      await expect(region(page, "Standing rulings")).toBeVisible();
    },
  },
  {
    name: "mobile tabs: context",
    mobileOnly: true,
    setup: async (page, fake) => {
      await project(page, fake);
      await mobileTab(page, /^Context/).click();
      await expect(region(page, "Context")).toBeVisible();
    },
  },
  {
    name: "DAG override dialog",
    setup: async (page, fake) => {
      await signIn(page, fake, `/items/${dagCapped.id}`);
      await choose(page, "Override");
      await expect(page.getByRole("dialog")).toContainText("Override the DAG cap?");
    },
  },
  {
    name: "revoke confirm",
    setup: async (page, fake) => {
      await signIn(page, fake, `/items/${prGranted.id}`);
      await choose(page, "Take back merge approval");
      await expect(page.getByRole("dialog")).toContainText("Take back merge approval?");
    },
  },
  {
    name: "System with host, socket, terminals",
    setup: async (page, fake) => {
      fake.setSystem(systemFields);
      await page.clock.setFixedTime(SYS_NOW);
      await signIn(page, fake, "/system");
      await expect(page.locator("main h1")).toHaveText("pernixd on build-mac");
      await expect(region(page, "Orca")).toContainText("5 with Pernix items");
    },
  },
  {
    name: "Assignments with push time",
    setup: async (page, fake, isMobile) => {
      fake.setItem(ASSIGN.pushed);
      await page.clock.setFixedTime(SYS_NOW);
      const id = ASSIGN.pushed.id;
      await signIn(page, fake, isMobile ? `/items/${id}` : `/items/${id}/assignments`);
      await expect(region(page, "Assignments")).toContainText("4e1b9c0 · 5m ago");
    },
  },
];

for (const scheme of ["light", "dark"] as const)
  for (const s of W5_STATES)
    test(`axe W5: ${s.name} ${scheme}`, async ({ fake, page, isMobile }) => {
      test.skip(!!s.mobileOnly && !isMobile, "mobile tabs are the mobile layout");
      await page.emulateMedia({ colorScheme: scheme });
      await s.setup(page, fake, isMobile);
      await scan(page, s.name, scheme);
    });

// IT5 (R8.2-R8.4): approved marks and the offline look keep 4.5:1 in both modes.
for (const scheme of ["light", "dark"] as const) {
  test(`axe: offline board ${scheme}`, async ({ fake, page, isMobile }) => {
    fake.setBoard(boardOf(24));
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, "/board");
    await expect(page.locator(".px-conn--connected")).toBeVisible();
    if (isMobile) {
      // The approved marks sit on Planned (entry 1 of boardOf(24)).
      await page.locator(".px-switch__current").click();
      await page
        .getByRole("dialog", { name: "Status" })
        .locator(".px-switch__row")
        .filter({ has: page.locator(".px-switch__name", { hasText: /^Planned$/ }) })
        .click();
    }
    await expect(page.locator(".px-card .px-pip--approved").first()).toBeVisible();
    fake.down(true);
    await expect(page.locator(".px-board--dim")).toBeVisible();
    await scan(page, "/board offline", scheme);
  });
}

// it_b7576f0eba: the doc marks in the Docs tab keep 4.5:1 letters in both modes. axe reports
// one-letter marks as incomplete, not as violations, so the contrast is measured here.
test("axe: Spec docs tab doc marks in light and dark", async ({ fake, page, isMobile }) => {
  test.skip(isMobile, "same screen as desktop (A10)");
  const contrasts = (els: Element[]) => {
    const ctx = document
      .createElement("canvas")
      .getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D;
    const lum = (css: string) => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = css;
      ctx.fillRect(0, 0, 1, 1);
      const [r, g, b] = [...ctx.getImageData(0, 0, 1, 1).data].map((v) => {
        const s = v / 255;
        return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    // A missing mark has a transparent background: its real one is the nearest opaque ancestor.
    const opaque = (el: Element) => {
      let e: Element | null = el;
      while (e && !/^rgb\(/.test(getComputedStyle(e).backgroundColor)) e = e.parentElement;
      return e ? getComputedStyle(e).backgroundColor : "rgb(255, 255, 255)";
    };
    return els.map((el) => {
      const [a, b] = [lum(getComputedStyle(el).color), lum(opaque(el))];
      return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    });
  };
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page, fake, `/items/${SPEC}/docs`);
    await expect(page.locator(".px-docswitch .px-pip--approved").first()).toBeVisible();
    expect(await page.locator(".px-pip--missing").count(), scheme).toBeGreaterThan(0);
    const ratios = await page.locator(".px-pip--approved, .px-pip--missing").evaluateAll(contrasts);
    expect(ratios.length, scheme).toBeGreaterThan(0);
    for (const ratio of ratios) expect(ratio, scheme).toBeGreaterThanOrEqual(4.5);
    await scan(page, `/items/${SPEC}/docs ${scheme}`, scheme);
  }
});
