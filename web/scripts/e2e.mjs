// Runs Playwright with a scrubbed env so nothing outside web/ is read or written (R11.4).
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const web = fileURLToPath(new URL("..", import.meta.url));
const home = `${web}.cache/home`;
mkdirSync(home, { recursive: true });

const env = { ...process.env };
for (const key of Object.keys(env)) {
  if (key === "CLAUDE_CONFIG_DIR" || key.startsWith("ORCA_")) delete env[key];
}
env.HOME = home;
env.USERPROFILE = home;
env.PLAYWRIGHT_BROWSERS_PATH = `${web}.cache/ms-playwright`;

const [cmd, ...rest] = process.argv.slice(2);
const args =
  cmd === "install"
    ? ["install", "--only-shell", "chromium"]
    : ["test", ...(cmd === undefined ? [] : [cmd]), ...rest];
// Run cli.js via node: spawning a .cmd shim with shell:false throws EINVAL on Windows.
const cli = join(web, "node_modules/@playwright/test/cli.js");
const child = spawn(process.execPath, [cli, ...args], {
  cwd: web,
  env,
  stdio: "inherit",
  shell: false,
});
child.on("error", (err) => {
  console.error(err);
  process.exit(1);
});
child.on("exit", (code, signal) => process.exit(code ?? (signal ? 1 : 0)));
