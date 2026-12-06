# End-to-end testing

Browser tests live in `e2e/` and run with Playwright against the playground app, in a desktop (1280x800) and a mobile (375x812) project. They cover what the HTTP tests cannot: layout, pinned columns, dialogs, keyboard use, light and dark themes, accessibility checks.

```sh
npm run test:e2e
npx playwright test e2e/index.spec.ts --project=desktop
```

`npm run test:e2e` starts the app itself (`e2e/serve.mjs`): it builds the frontend, builds the playground binary, creates a fresh SQLite database in `e2e/.run`, seeds it, and serves it with a queue worker. A sign-in is recorded once by `e2e/auth.setup.ts` and reused.

| Variable | Effect |
| --- | --- |
| `E2E_SKIP_BUILD=1` | Skip `npm run build`. Use it when the assets in `public/build` are current. |
| `E2E_REUSE=1` | Reuse a server already listening on the port instead of starting one. |
| `E2E_PORT` | The port, `8765` by default. |

Run one spec file at a time while working, for example `E2E_SKIP_BUILD=1 npx playwright test e2e/index.spec.ts --project=desktop`. Failures keep a trace and a screenshot in `e2e/test-results`.
