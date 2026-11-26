// Starts the `web_host` smoke daemon once for the run and exports its URL, data dir and item.
import { spawn } from "node:child_process";
import { isAbsolute } from "node:path";

const START_MS = 120_000;
const STOP_MS = 10_000;

function required(name: string): string {
  const v = process.env[name];
  if (!v || !isAbsolute(v)) throw new Error(`${name} must be set to an absolute path`);
  return v;
}

export default async function setup(): Promise<() => Promise<void>> {
  required("PERNIX_CLI");
  // Env is already scrubbed and HOME is scratch (scripts/e2e.mjs).
  const host = spawn(required("PERNIX_WEB_HOST"), [], {
    shell: false,
    stdio: ["pipe", "pipe", "pipe"],
  });
  let stderr = "";
  host.stderr.on("data", (b: Buffer) => {
    stderr += b.toString();
  });
  const line = await new Promise<string>((resolve, reject) => {
    let out = "";
    const fail = (why: string) => {
      host.kill();
      reject(new Error(`web_host ${why}\n${stderr}`));
    };
    const timer = setTimeout(() => fail(`printed nothing within ${START_MS} ms`), START_MS);
    host.on("error", (e) => fail(`failed to start: ${e.message}`));
    host.on("exit", (code) => fail(`exited with ${code} before printing`));
    host.stdout.on("data", (b: Buffer) => {
      out += b.toString();
      const nl = out.indexOf("\n");
      if (nl < 0) return;
      clearTimeout(timer);
      host.removeAllListeners("exit");
      resolve(out.slice(0, nl));
    });
  });
  const info = JSON.parse(line) as { ui: string; data: string; item: string };
  process.env.PERNIX_UI = info.ui;
  process.env.PERNIX_DATA = info.data;
  process.env.PERNIX_ITEM = info.item;

  return async () => {
    if (host.exitCode !== null) return;
    const exited = new Promise<void>((resolve) => host.once("exit", () => resolve()));
    host.stdin.end();
    const timer = setTimeout(() => host.kill(), STOP_MS);
    await exited;
    clearTimeout(timer);
  };
}
