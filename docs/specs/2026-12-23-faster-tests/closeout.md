# Closeout: faster-tests

- 2026-12-28 (it_07c4c879c4): design C2 says a test runs on `mobile` only if it reads `isMobile` or is a `MOBILE_PAGES` page, and every other test skips. `web/e2e/axe.spec.ts` differs: page scans run on the phone only for `MOBILE_PAGES` (`:96`), a test not built for the phone starts with `test.skip(isMobile, "same screen as desktop (A10)")` (`:106`), and tests that never read `isMobile` (`:125`, `:143`, `:156`) run on both projects.
