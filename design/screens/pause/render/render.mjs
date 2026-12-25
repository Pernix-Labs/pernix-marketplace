// Bundles mock.tsx with the web app's own Vite and Preact into $PAUSE_OUT/mock.js (design-only, never shipped).
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const web = join(here, "../../../../web");
const { build } = await import(join(web, "node_modules/vite/dist/node/index.js"));
await build({
  configFile: false,
  logLevel: "warn",
  root: here,
  resolve: { alias: [{ find: /^preact(\/.*)?$/, replacement: `${join(web, "node_modules/preact")}$1` }] },
  oxc: { jsx: { runtime: "automatic", importSource: "preact" } },
  build: {
    outDir: process.env.PAUSE_OUT,
    emptyOutDir: true,
    minify: false,
    lib: { entry: join(here, "mock.tsx"), formats: ["iife"], name: "pxPauseMock", fileName: () => "mock.js", cssFileName: "mock" },
    rolldownOptions: { output: { assetFileNames: "mock.[ext]" } },
  },
});
