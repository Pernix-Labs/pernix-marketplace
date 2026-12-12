import { defineConfig } from "vitest/config";

export default defineConfig({
  worker: { format: "es" },
  build: {
    outDir: "dist",
    manifest: true,
    rolldownOptions: {
      output: { codeSplitting: { groups: [{ name: "index", tags: ["$initial"] }] } },
    },
  },
  test: {
    environment: "node",
    include: ["src/**/*.test.ts", "src/**/*.test.tsx", "scripts/**/*.test.mjs"],
  },
});
