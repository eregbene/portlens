// Clicks through the real Windows app and saves the README pictures.
// Needs a test build, because the normal app has no debug port:
//   npx @tauri-apps/cli@2 build --no-bundle --config docs/ui-check.json
//   node docs/ui-check.mjs target/release/portlens-app.exe
// It only ever stops the demo servers it starts itself.
import { spawn } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";

const DEBUG_PORT = 9377;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, fn, ms = 15000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(150)) {
    const value = await fn().catch(() => null);
    if (value) return value;
  }
  throw new Error(`Timed out: ${what}`);
}

const dir = mkdtempSync(join(tmpdir(), "portlens-ui-"));
const servers = [["demo-shop", 3000], ["demo-blog", 5173], ["demo-api", 8080]].map(([name, port]) => {
  const cwd = join(dir, name);
  mkdirSync(cwd);
  writeFileSync(join(cwd, "package.json"), JSON.stringify({ name }));
  writeFileSync(join(cwd, "server.js"), `require("http").createServer((q, r) => r.end("hi")).listen(${port}, "127.0.0.1")`);
  return spawn(process.execPath, ["server.js"], { cwd, stdio: "inherit" });
});
const app = spawn(process.argv[2]);

try {
  const page = await until("app window", async () =>
    (await (await fetch(`http://127.0.0.1:${DEBUG_PORT}/json`)).json()).find((t) => t.type === "page"));
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, bad) => { ws.onopen = ok; ws.onerror = bad; });
  let id = 0;
  const waiting = new Map(), problems = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) { waiting.get(m.id)(m); waiting.delete(m.id); }
    if (m.method === "Runtime.exceptionThrown" || (m.method === "Log.entryAdded" && m.params.entry.level === "error")) problems.push(JSON.stringify(m.params));
  };
  const send = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const js = async (expression) => {
    const { result } = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description);
    return result.result.value;
  };
  const shot = async (name) =>
    writeFileSync(new URL(name, import.meta.url), Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64"));
  await send("Runtime.enable");
  await send("Log.enable");

  await until("first scan", () => js(`ports.length > 0`));
  // Only demo rows on screen, so nothing private ends up in the pictures.
  await js(`$("search").value = "demo-"; render()`);
  await until("demo rows", () => js(`document.querySelectorAll("li").length === 3`));
  assert.deepEqual(await js(`[...document.querySelectorAll("li")].map(l => l.querySelector(".port").textContent + " " + l.querySelector(".title").textContent)`),
    ["3000 demo-shop", "5173 demo-blog", "8080 demo-api"]);
  for (const theme of ["light", "dark"]) {
    await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
    await sleep(200);
    await shot(`${theme}.png`);
  }

  const stop = `document.querySelector('[data-key^="stop-3000-${servers[0].pid}-"]')`;
  await js(`${stop}.click()`);
  assert.equal(await js(`${stop}.textContent`), "Really stop?");
  assert.equal(servers[0].exitCode, null, "one click must not stop anything");
  await shot("confirm.png");
  await sleep(4300);
  assert.equal(await js(`${stop}.textContent`), "Stop", "the question should time out");
  await js(`${stop}.click(); ${stop}.click()`);
  await until("server to stop", async () => servers[0].exitCode !== null || servers[0].signalCode !== null);
  await until("row to go", () => js(`!${stop} && $("message").textContent === "Stopped demo-shop. Port 3000 is free."`));

  // A stale request must be refused and leave the other server running.
  assert.match(await js(`invoke("stop_port", { port: 5173, pid: ${servers[1].pid}, started: 1 }).then(() => "stopped", String)`), /Nothing was stopped/);
  assert.equal(servers[1].exitCode, null);

  await js(`$("search").value = ""; $("system").checked = true; render()`);
  assert.equal(await js(`ports.filter(e => e.protected).length > 0 && [...document.querySelectorAll("li")].filter(l => l.textContent.includes("svchost.exe") && l.querySelector("button")).length`), 0);
  await js(`$("search").value = "zzzz"; render()`);
  assert.equal(await js(`$("count").textContent`), "No matching ports");
  assert.deepEqual(problems, []);
  console.log("UI check passed");
} finally {
  app.kill();
  servers.forEach((s) => s.kill());
  await sleep(1000);
  try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch { console.log(`Left behind: ${dir}`); }
}
