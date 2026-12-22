const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const REFRESH_MS = 2000;
let ports = [], shown = "", asking = "", askTimer, stopping = "";

const keyOf = (e) => `${e.port}-${e.pid}-${e.started}`;

function make(tag, className, text) {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text; // names come from other programs: never treat them as HTML
  return node;
}

function age(started) {
  if (!started) return "";
  const min = Math.max(0, Math.floor((Date.now() / 1000 - started) / 60));
  if (min < 1) return "just started";
  if (min < 60) return `${min} min`;
  if (min < 1440) return `${Math.floor(min / 60)} h`;
  const days = Math.floor(min / 1440);
  return `${days} day${days > 1 ? "s" : ""}`;
}

function say(text, isError = false) {
  $("message").textContent = text;
  $("message").classList.toggle("error", isError);
}

function row(e) {
  const key = keyOf(e), li = make("li", "", ""), what = make("div", "what", "");
  const detail = make("div", "detail", [e.project && e.name, `pid ${e.pid}`, age(e.started)].filter(Boolean).join(" · "));
  if (e.exposed) {
    const badge = make("span", "exposed", " · open to network");
    badge.title = `Listening on ${e.addresses.join(", ")}. Your firewall may still block other devices.`;
    detail.append(badge);
  }
  what.append(make("div", "title", e.project || e.name), detail);
  what.title = [e.project_dir, e.command].filter(Boolean).join("\n");

  const actions = make("div", "actions", "");
  if (e.protected) {
    actions.append(make("span", "detail", "System"));
  } else {
    const open = make("button", "", "Open");
    open.dataset.key = `open-${key}`;
    open.setAttribute("aria-label", `Open localhost:${e.port} in the browser`);
    open.onclick = () => invoke("open_port", { port: e.port }).catch((err) => say(String(err), true));
    const sure = asking === key;
    const stop = make("button", sure ? "stop sure" : "stop", stopping === key ? "Stopping" : sure ? "Really stop?" : "Stop");
    stop.dataset.key = `stop-${key}`;
    stop.disabled = stopping === key;
    stop.setAttribute("aria-label", `${sure ? "Really stop" : "Stop"} ${e.project || e.name} on port ${e.port}`);
    stop.onclick = () => (sure ? stopPort(e) : ask(key));
    actions.append(open, stop);
  }
  li.append(make("div", "port", e.port), what, actions);
  return li;
}

function ask(key) {
  asking = key;
  clearTimeout(askTimer);
  askTimer = setTimeout(() => { asking = ""; render(); }, 4000);
  render();
}

async function stopPort(e) {
  clearTimeout(askTimer);
  asking = "";
  stopping = keyOf(e);
  render();
  try {
    await invoke("stop_port", { port: e.port, pid: e.pid, started: e.started });
    say(`Stopped ${e.project || e.name}. Port ${e.port} is free.`);
  } catch (err) {
    say(String(err), true);
  }
  stopping = "";
  await refresh();
}

function render() {
  const words = $("search").value.toLowerCase().split(/\s+/).filter(Boolean);
  const list = ports.filter((e) => {
    const text = `${e.port} ${e.project || ""} ${e.name} ${e.pid}`.toLowerCase();
    return ($("system").checked || !e.protected) && words.every((w) => text.includes(w));
  }).sort((a, b) => !a.project - !b.project || a.port - b.port); // projects first
  // Redraw only when something visible changed, so hover and focus survive the refresh.
  const next = JSON.stringify([asking, stopping, list.map((e) => [keyOf(e), e.project, e.exposed, age(e.started)])]);
  if (next === shown) return;
  shown = next;
  const focused = document.activeElement?.dataset?.key;
  $("list").replaceChildren(...list.map(row));
  if (focused) document.querySelector(`[data-key="${focused}"]`)?.focus();
  $("count").textContent = list.length ? `${list.length} port${list.length > 1 ? "s" : ""} in use` : "No matching ports";
}

async function refresh() {
  try {
    ports = await invoke("list_ports");
    if ($("message").dataset.scan) { delete $("message").dataset.scan; say(""); }
    render();
  } catch (err) {
    $("message").dataset.scan = "1";
    say(String(err), true);
  }
}

async function loop() {
  if (!document.hidden) await refresh();
  setTimeout(loop, REFRESH_MS);
}

$("search").oninput = render;
$("system").onchange = render;
document.addEventListener("keydown", (e) => {
  if ((e.key === "f" && (e.ctrlKey || e.metaKey)) || (e.key === "/" && document.activeElement !== $("search"))) {
    e.preventDefault();
    $("search").select();
  }
});
loop();
