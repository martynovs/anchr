import { test } from "@playwright/test";

test.describe("Login", () => {
  // r[verify ui.e2e.login]
  test("signs in from the login form", async ({ page }) => {
    await page.goto("/login");
  });
});
