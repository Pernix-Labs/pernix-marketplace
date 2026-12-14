import { defineConfig } from "vitest/config";
import { entryModules } from "./scripts/check-size.mjs";

export default defineConfig({
  plugins: [entryModules()],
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
