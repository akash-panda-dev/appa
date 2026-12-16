import { defineAppaConfig } from "@appa/commands"

// Appa runs this file itself and reloads it when you save. It is plain
// TypeScript or JavaScript with no npm packages: transformations return text.
// fetch and node:child_process are there once you allow them in Appa; see
// https://github.com/akash-panda-dev/appa/blob/dev/docs/transforms.md
export default defineAppaConfig({
  // Transformations appear as optional final steps in every dictation mode.
  transformations: {
    "trim-whitespace": {
      name: "Trim whitespace",
      description: "Remove leading and trailing whitespace",
      transform: (text) => text.trim(),
    },
  },
})
