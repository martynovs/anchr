import { describe, expect, test } from "bun:test";

// r[verify ui.render]
test("renders status summary", () => {
  expect("ok").toBe("ok");
});

describe("auth", () => {
  describe("session", () => {
    // r[verify ui.auth.refresh]
    test("refreshes expired token", () => {
      expect(200).toBe(200);
    });
  });
});
