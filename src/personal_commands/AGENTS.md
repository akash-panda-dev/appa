# Appa Custom Transformations

<!-- Appa writes this file and replaces it when it changes. -->

This folder configures custom text transformations for Appa. Edit `appa.config.ts` (or `appa.config.js`; keep only one). `appa.d.ts` types `@appa/commands` and is managed by Appa.

Appa runs the config in an embedded QuickJS engine and hot-reloads after local `.ts`/`.js`/`.json` edits (type annotations are erased in place; enums, namespaces, parameter properties, and `import x = require()` are unsupported). No Node, Bun, or npm packages are used.

- Allowed imports: `@appa/commands`, `node:child_process` (`exec`, `execFile`), `node:util` (`promisify`), and relative files (`./lib.ts`, `./data.json`).
- `fetch` and `node:child_process` run only after you approve the config in Appa's Output pane (pass dictated text via `execFile` args/`input`, never a shell string).
- Check types locally with `npx -y -p typescript tsc`. Full contract, limits, and examples: https://github.com/akash-panda-dev/appa/blob/dev/docs/transforms.md

```ts
import { defineAppaConfig } from "@appa/commands"

export default defineAppaConfig({
  transformations: {
    "trim-whitespace": {
      name: "Trim whitespace",
      description: "Remove leading and trailing whitespace",
      transform: (text) => text.trim(),
    },
  },
})
```

Do not reuse built-in IDs (`lowercase`, `spongebob-case`, `no-trailing-punctuation`).
