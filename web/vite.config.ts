import { defineConfig } from "vitest/config";

export default defineConfig({
  build: { outDir: "dist" },
  test: {
    environment: "node",
    include: ["src/**/*.test.tsx", "scripts/**/*.test.mjs"],
  },
});
