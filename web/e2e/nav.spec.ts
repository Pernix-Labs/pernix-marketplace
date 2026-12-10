import { item, withProjects } from "./fake/fixtures";
import { expect, test } from "./test";

// web-nav F1: the item's project crumb opens the project by its Orca key, never the first by name.
test("F1: the project crumb of a pernix-e2e-sandbox item opens pernix-e2e-sandbox", async ({
  fake,
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the breadcrumb is desktop only (1440x900)");
  fake.setSystem(withProjects());
  fake.setItem({ ...item("it_00000000f1"), title: "Sandbox item", project: "pernix-e2e-sandbox" });
  await page.request.post("/api/session", { data: { token: fake.issueToken() } });
  await page.goto("/items/it_00000000f1");
  await expect(page.getByRole("heading", { level: 1, name: "Sandbox item" })).toBeVisible();
  await page
    .getByRole("navigation", { name: "Breadcrumb" })
    .getByRole("link", { name: "pernix-e2e-sandbox" })
    .click();
  await expect(page).toHaveURL(/\/project\?p=orca-1$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("pernix-e2e-sandbox");
  await expect(page.getByRole("heading", { name: "Claude-Forvox-PA" })).toHaveCount(0);
});
