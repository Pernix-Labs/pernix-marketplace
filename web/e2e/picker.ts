import type { Locator, Page } from "@playwright/test";

/** An agent, model or effort picker. By role: until /api/agents is read the field is a read-only input with the same label, and a click there opens nothing. */
export const agentPicker = (within: Page | Locator, label: string) =>
  within.getByRole("button", { name: label, exact: true });
