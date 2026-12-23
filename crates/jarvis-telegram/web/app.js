/* J.A.R.V.I.S. Remote — мини-приложение Telegram */
"use strict";

const tg = window.Telegram && window.Telegram.WebApp;
const INIT = (tg && tg.initData) || sessionStorage.getItem("jarvis_init") || "";
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
let LANG = localStorage.getItem("jarvis_lang") || "en";
const L = (en, ru) => (LANG === "ru" ? ru : en);
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

// ================================================================== API
class AuthError extends Error {}

async function api(method, body = {}) {
  let r;
  try {
    r = await fetch("api/" + method, {
      method: "POST", headers: { "Content-Type": "application/json", "X-Init-Data": INIT, "X-Lang": LANG }, body: JSON.stringify(body),
    });
  } catch (e) {
    throw new Error(L("No connection to the computer.", "Нет связи с компьютером."));
  }
  if (r.status === 401 || r.status === 403) throw new AuthError(r.status === 403 ? "owner" : "sign");
  if (!r.ok) throw new Error(L("The computer did not answer (", "Компьютер не ответил (") + r.status + ")");
  const j = await r.json();
  if (!j.ok) throw new Error(j.error || "error");
  return j.data;
}

async function apiBlob(method, body = {}) {
  const r = await fetch("api/" + method, {
    method: "POST", headers: { "Content-Type": "application/json", "X-Init-Data": INIT, "X-Lang": LANG }, body: JSON.stringify(body),
  });
  if (r.status === 401 || r.status === 403) throw new AuthError("sign");
  if (!r.ok) throw new Error("HTTP " + r.status);
  return r.blob();
}

// Обёртка для кнопок: выполнить, показать результат или ошибку
async function act(fn, okText) {
  try {
    const res = await fn();
    haptic("success");
    if (okText) toast(okText);
    return res;
  } catch (e) {
    fail(e);
  }
}

function fail(e) {
  if (e instanceof AuthError) return showGate(e.message);
  // ответ пришёл после ухода с экрана: элементов уже нет — молча пропускаем
  if (e instanceof TypeError && /null|undefined/.test(e.message)) return console.warn(e);
  haptic("error");
  toast(e.message || String(e), true);
}

// ================================================================== Telegram и утилиты
function haptic(kind) {
  try {
    if (!tg || !tg.HapticFeedback) return;
    if (kind === "success" || kind === "error" || kind === "warning") tg.HapticFeedback.notificationOccurred(kind);
    else tg.HapticFeedback.impactOccurred(kind || "light");
  } catch (_) {}
}

function confirmBox(text) {
  return new Promise(res => {
    if (tg && tg.showConfirm && tg.platform !== "unknown") tg.showConfirm(text, ok => res(!!ok));
    else res(window.confirm(text));
  });
}

function openLink(url) {
  if (tg && tg.openLink && tg.platform !== "unknown") tg.openLink(url); else window.open(url, "_blank");
}

function toast(text, err = false) {
  const t = $("#toast");
  t.textContent = text; t.classList.toggle("err", err); t.classList.add("show");
  clearTimeout(t._h); t._h = setTimeout(() => t.classList.remove("show"), err ? 4200 : 2600);
}

function loader() { return `<div class="loader"><i></i>${L("LOADING", "ЗАГРУЗКА")}</div>`; }
function debounce(fn, ms) { let h; return (...a) => { clearTimeout(h); h = setTimeout(() => fn(...a), ms); }; }
function barCls(p) { return p >= 92 ? "crit" : p >= 80 ? "warn" : ""; }

// ================================================================== навигация
const stack = [];
let current = null;      // { name, params, view }
let timers = [];

function every(fn, ms) { const h = setInterval(fn, ms); timers.push(h); return h; }
function clearTimers() { timers.forEach(clearInterval); timers = []; }

function go(name, params = {}, replace = false) {
  if (current && !replace) stack.push({ name: current.name, params: current.params });
  render(name, params);
}

function back() {
  closeSheet();
  const prev = stack.pop();
  if (prev) render(prev.name, prev.params); else render("home", {});
}

function render(name, params) {
  clearTimers();
  if (current && current.view.leave) current.view.leave();
  const view = VIEWS[name];
  current = { name, params, view };
  const root = $("#view");
  root.innerHTML = "";
  window.scrollTo(0, 0);
  setHeader(view, params);
  view.render(root, params);
  const isHome = name === "home";
  $("#backBtn").classList.toggle("hidden", isHome);
  if (tg && tg.BackButton) isHome ? tg.BackButton.hide() : tg.BackButton.show();
}

function setHeader(view, params) {
  $("#title").textContent = view.title ? view.title(params) : "J.A.R.V.I.S.";
  $("#subtitle").textContent = view.sub ? view.sub(params) : "REMOTE LINK";
}

function rerender() { if (current) render(current.name, current.params); }

// ================================================================== лист действий
function openSheet(html, bind) {
  const sh = $("#sheet");
  sh.innerHTML = html;
  sh.classList.remove("hidden"); $("#sheetBackdrop").classList.remove("hidden");
  if (bind) bind(sh);
}
function closeSheet() { $("#sheet").classList.add("hidden"); $("#sheetBackdrop").classList.add("hidden"); }

// ================================================================== язык
function setLang(code, save = true) {
  LANG = code;
  if (save) { localStorage.setItem("jarvis_lang", code); haptic("light"); }
  document.documentElement.lang = code;
  $$("#langSwitch button").forEach(b => b.classList.toggle("active", b.dataset.lang === code));
  rerender();
}

// ================================================================== общие куски интерфейса
function gaugeHtml(id, name) {
  return `<div class="gauge" id="${id}"><svg viewBox="0 0 120 120"><circle class="g-bg" cx="60" cy="60" r="50"/><circle class="g-val" cx="60" cy="60" r="50"/></svg>
    <div class="g-num"><b>0</b><small>%</small></div><div class="g-name">${name}</div></div>`;
}
function setGauge(el, v) {
  if (!el) return;
  v = Math.round(v);
  el.querySelector(".g-val").style.strokeDashoffset = 314.16 * (1 - v / 100);
  el.querySelector(".g-num b").textContent = v;
  el.classList.toggle("warn", v >= 75 && v < 90); el.classList.toggle("crit", v >= 90);
}
function driveHtml(d, clickable) {
  return `<div class="drive ${clickable ? "item" : ""}" ${clickable ? `data-path="${esc(d.root)}"` : ""} style="${clickable ? "display:block" : ""}">
    <div class="drive-head"><div><b>${esc(d.root.slice(0, 2))}</b>${esc(d.label || L("Local disk", "Локальный диск"))}</div>
    <span>${esc(d.free)} ${L("free of", "своб. из")} ${esc(d.total)}</span></div>
    <div class="bar ${barCls(d.percent)}"><i style="width:${d.percent}%"></i></div></div>`;
}
function itemHtml({ ico, name, meta = "", side = "", data = "", chev = true }) {
  return `<div class="item" ${data}><div class="ico">${ico}</div><div class="body"><div class="name">${esc(name)}</div>
    ${meta ? `<div class="meta">${esc(meta)}</div>` : ""}</div>${side ? `<div class="side">${esc(side)}</div>` : ""}${chev ? `<div class="chev">›</div>` : ""}</div>`;
}

// ================================================================== разделы
const TILES = () => [
  ["files", "📂", L("Files", "Файлы")], ["search", "🔎", L("Search", "Поиск")], ["screen", "🖥", L("Screen", "Экран")],
  ["pad", "🖱", L("Touchpad", "Тачпад")], ["keys", "⌨️", L("Keyboard", "Клавиатура")], ["sound", "🔊", L("Sound", "Звук")],
  ["procs", "🗂", L("Processes", "Процессы")], ["apps", "🚀", L("Apps", "Программы")], ["power", "⚡", L("Power", "Питание")],
  ["clip", "📋", L("Clipboard", "Буфер")],
  ["cmds", "🎙", "Jarvis"], ["film", "🎬", L("Movies", "Фильмы")], ["settings", "⚙️", L("Settings", "Настройки")],
];

const VIEWS = {};

// ------------------------------------------------------------------ главная
VIEWS.home = {
  title: () => "J.A.R.V.I.S.",
  sub: () => "REMOTE LINK",
  render(root) {
    root.innerHTML = `
      <section class="panel"><div class="hero">
        <div class="reactor"><svg viewBox="0 0 300 300">
          <defs><radialGradient id="cg"><stop offset="0" stop-color="#19e3ff" stop-opacity=".9"/><stop offset=".5" stop-color="#19e3ff" stop-opacity=".3"/><stop offset="1" stop-color="#19e3ff" stop-opacity="0"/></radialGradient></defs>
          <circle class="r-glow" cx="150" cy="150" r="80" fill="url(#cg)"/>
          <g class="ring r1"><circle cx="150" cy="150" r="138" stroke-dasharray="2 10"/></g>
          <g class="ring r2"><circle cx="150" cy="150" r="122" stroke-dasharray="120 30 40 30"/></g>
          <g class="ring r3"><circle cx="150" cy="150" r="104" stroke-dasharray="6 6"/></g>
          <g class="ring r4"><circle cx="150" cy="150" r="88" stroke-dasharray="200 60"/></g>
          <circle class="r-core" cx="150" cy="150" r="56"/></svg>
          <div class="reactor-label">ONLINE</div></div>
        <div class="hero-info">
          <div class="chip"><i></i>LINK</div>
          <div class="hero-host" id="hHost">—</div>
          <div class="kv"><span>${L("User", "Пользователь")}</span><b id="hUser">—</b></div>
          <div class="kv"><span>${L("Uptime", "Время работы")}</span><b id="hUp">—</b></div>
          <div class="kv hidden" id="hBatRow"><span>${L("Battery", "Батарея")}</span><b id="hBat">—</b></div>
        </div></div></section>
      <section class="panel"><div class="p-title"><span>${L("Telemetry", "Телеметрия")}</span><em id="hOs">SYS</em></div>
        <div class="gauges">${gaugeHtml("gCpu", L("Processor", "Процессор"))}${gaugeHtml("gRam", L("Memory", "Память"))}</div>
        <div class="kv" style="margin-top:8px"><span>RAM</span><b id="hRam">—</b></div></section>
      <section class="panel"><div class="p-title"><span>${L("Drives", "Накопители")}</span><em>STORAGE</em></div><div id="hDrives">${loader()}</div></section>
      <div class="tiles">${TILES().map(([id, ico, lbl], i) =>
        `<div class="tile" data-go="${id}"><span class="idx">${String(i + 1).padStart(2, "0")}</span><span class="ico">${ico}</span><span class="lbl">${lbl}</span></div>`).join("")}</div>`;
    $$(".tile", root).forEach(t => t.addEventListener("click", () => { haptic(); go(t.dataset.go); }));
    $("#hDrives", root).addEventListener("click", e => {
      const d = e.target.closest("[data-path]"); if (d) go("files", { path: d.dataset.path });
    });
    const load = async () => {
      try {
        const d = await api("dash");
        if (current.name !== "home" || !$("#hHost")) return;
        if (!localStorage.getItem("jarvis_lang") && d.lang !== LANG) return setLang(d.lang, false);  // язык ПК, пока не выбран свой
        $("#hHost").textContent = d.host; $("#hUser").textContent = d.user; $("#hUp").textContent = d.uptime;
        $("#hOs").textContent = d.os.toUpperCase();
        $("#hRam").textContent = `${d.ram_used} / ${d.ram_total}`;
        if (d.battery) { $("#hBatRow").classList.remove("hidden"); $("#hBat").textContent = d.battery.percent + "%" + (d.battery.plugged ? " ⚡" : ""); }
        setGauge($("#gCpu"), d.cpu); setGauge($("#gRam"), d.ram);
        $("#hDrives").innerHTML = d.drives.map(x => driveHtml(x, true)).join("");
        SHOW_HIDDEN = d.show_hidden;
      } catch (e) { fail(e); }
    };
    load(); every(load, 3000);
  },
};
let SHOW_HIDDEN = false;

// ------------------------------------------------------------------ файлы
const PAGE = 150;
VIEWS.files = {
  title: p => p.path ? (p.path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p.path) : L("This PC", "Этот компьютер"),
  sub: p => p.path ? "FILESYSTEM" : "DRIVES",
  render(root, p) { p.path ? this.folder(root, p.path) : this.home(root); },

  async home(root) {
    root.innerHTML = loader();
    try {
      const d = await api("fs.home");
      root.innerHTML = `
        <section class="panel"><div class="p-title"><span>${L("Drives", "Диски")}</span><em>${d.drives.length}</em></div>
          <div class="list" id="drv">${d.drives.map(x => driveHtml(x, true)).join("")}</div></section>
        <section class="panel"><div class="p-title"><span>${L("Places", "Папки")}</span><em>QUICK</em></div>
          <div class="list" id="plc">${d.places.map(x => itemHtml({ ico: "", name: x.title, meta: x.path, data: `data-path="${esc(x.path)}"` })).join("")}
          ${itemHtml({ ico: "📥", name: L("Bot downloads", "Загрузки бота"), meta: d.downloads, data: `data-path="${esc(d.downloads)}"` })}</div></section>
        <div class="row"><button class="btn big" id="toSearch">🔎 ${L("Find a file", "Найти файл")}</button></div>
        <section class="panel"><div class="p-title"><span>${L("Open a path", "Открыть путь")}</span></div>
          <div class="row"><input class="input mono" id="pathIn" placeholder="D:\\Photos" spellcheck="false"><button class="btn" id="pathGo" style="flex:none">→</button></div></section>`;
      // В quick_places иконка уже в начале названия
      $$("#plc .item", root).forEach(it => { const n = it.querySelector(".name"); const [ico, ...rest] = n.textContent.split(" ");
        if (rest.length && !/[\p{L}\d]/u.test(ico)) { it.querySelector(".ico").textContent = ico; n.textContent = rest.join(" "); } else it.querySelector(".ico").textContent = "📁"; });
      root.addEventListener("click", e => { const it = e.target.closest("[data-path]"); if (it) { haptic(); go("files", { path: it.dataset.path }); } });
      $("#toSearch", root).onclick = () => go("search", {});
      const openPath = () => { const v = $("#pathIn").value.trim(); if (v) go("files", { path: v }); };
      $("#pathGo", root).onclick = openPath;
      $("#pathIn", root).addEventListener("keydown", e => { if (e.key === "Enter") openPath(); });
    } catch (e) { fail(e); root.innerHTML = ""; }
  },

  async folder(root, path) {
    root.innerHTML = loader();
    let d;
    try { d = await api("fs.list", { path }); } catch (e) {
      fail(e);
      root.innerHTML = `<div class="err-box">${esc(e.message)}</div><div class="path">${esc(path)}</div>`;
      return;
    }
    const dirs = d.items.filter(i => i.dir).length;
    root.innerHTML = `
      <section class="panel">
        <div class="crumbs"><div class="path">${esc(d.path)}</div>
          ${d.parent ? `<button class="btn tiny" id="up">⬆ ${L("Up", "Вверх")}</button>` : `<button class="btn tiny" id="up">💽</button>`}</div>
        <div class="kv" style="margin-top:8px"><span>📁 ${dirs} · 📄 ${d.total - dirs}</span><b>${d.total > d.items.length ? L("first ", "первые ") + d.items.length : ""}</b></div>
      </section>
      <div class="toolbar">
        <button class="btn" id="tbSearch"><span>🔎</span>${L("Search here", "Искать здесь")}</button>
        <button class="btn" id="tbUpload"><span>📤</span>${L("Upload here", "Загрузить сюда")}</button>
        <button class="btn" id="tbZip"><span>📦</span>${L("Send ZIP", "Отправить ZIP")}</button>
        <button class="btn" id="tbOpen"><span>📍</span>${L("Open on PC", "Открыть на ПК")}</button>
      </div>
      <input class="input" id="filter" placeholder="${L("Filter this folder…", "Фильтр по папке…")}" spellcheck="false">
      <div class="progress hidden" id="upProg"><i></i></div>
      <section class="panel" style="padding-top:6px"><div class="list" id="list"></div><div id="moreBox"></div></section>`;
    $("#up", root).onclick = () => go("files", d.parent ? { path: d.parent } : {}, true);
    $("#tbSearch", root).onclick = () => go("search", { scope: d.path });
    $("#tbUpload", root).onclick = () => pickUpload(d.path);
    $("#tbZip", root).onclick = async () => {
      if (!await confirmBox(L("Pack this folder into a ZIP and send it to the chat?", "Упаковать папку в ZIP и отправить в чат?"))) return;
      toast(L("📦 Packing…", "📦 Упаковываю…"));
      act(() => api("fs.zip", { path: d.path }), L("📦 Sent to the chat", "📦 Отправлено в чат"));
    };
    $("#tbOpen", root).onclick = () => act(() => api("fs.reveal", { path: d.path }), L("📍 Opened on the PC", "📍 Открыто на ПК"));

    let shown = PAGE, items = d.items;
    const draw = () => {
      const q = $("#filter").value.trim().toLowerCase();
      const list = q ? items.filter(i => i.name.toLowerCase().includes(q)) : items;
      $("#list").innerHTML = list.length ? list.slice(0, shown).map((it, i) => itemHtml({
        ico: it.icon, name: it.name, meta: it.dir ? "" : `${it.hsize} · ${it.mtime}`, data: `data-i="${items.indexOf(it)}"`, chev: it.dir,
      })).join("") : `<div class="empty">${q ? L("Nothing matches.", "Ничего не найдено.") : L("The folder is empty.", "Папка пуста.")}</div>`;
      $("#moreBox").innerHTML = list.length > shown ? `<button class="btn more" style="width:100%" id="more">${L("Show more", "Показать ещё")} (${list.length - shown})</button>` : "";
      const m = $("#more"); if (m) m.onclick = () => { shown += PAGE; draw(); };
    };
    draw();
    $("#filter", root).addEventListener("input", debounce(() => { shown = PAGE; draw(); }, 150));
    $("#list", root).addEventListener("click", e => {
      const el = e.target.closest("[data-i]"); if (!el) return;
      const it = items[+el.dataset.i]; haptic();
      it.dir ? go("files", { path: it.path }) : fileSheet(it.path);
    });
  },
};

async function fileSheet(path) {
  openSheet(loader());
  let f;
  try { f = await api("fs.info", { path }); } catch (e) { closeSheet(); return fail(e); }
  openSheet(`
    <div class="sheet-head"><div class="ico">${f.icon}</div><div style="min-width:0"><div class="name">${esc(f.name)}</div>
      <div class="path" style="margin-top:4px">${esc(f.path)}</div></div></div>
    <div class="kv"><span>${L("Size", "Размер")}</span><b>${esc(f.hsize || "—")}</b></div>
    <div class="kv"><span>${L("Modified", "Изменён")}</span><b>${esc(f.mtime)}</b></div>
    ${f.big ? `<div class="warn-box">${L("Over 50 MB: a Telegram bot cannot send this file. Try a ZIP.", "Больше 50 МБ — бот не может отправить такой файл. Попробуйте ZIP.")}</div>` : ""}
    <button class="btn primary big" id="sSend">${f.big ? "🗜 " + L("Compress and send", "Сжать и отправить") : "📤 " + L("Send to Telegram", "Отправить в Telegram")}</button>
    <div class="grid2">
      <button class="btn" id="sOpen">▶ ${L("Open on PC", "Открыть на ПК")}</button>
      <button class="btn" id="sReveal">📍 ${L("Show in Explorer", "Показать в проводнике")}</button>
      <button class="btn" id="sFolder">📂 ${L("To folder", "К папке")}</button>
      <button class="btn danger" id="sDel">🗑 ${L("To Recycle Bin", "В корзину")}</button>
    </div>`, sh => {
    $("#sSend", sh).onclick = () => { toast(L("📤 Sending…", "📤 Отправляю…")); closeSheet();
      act(() => api(f.big ? "fs.zip" : "fs.send", { path: f.path }), L("✅ Sent to the chat", "✅ Отправлено в чат")); };
    $("#sOpen", sh).onclick = () => act(() => api("fs.open", { path: f.path }), L("▶ Opened on the PC", "▶ Открыто на ПК"));
    $("#sReveal", sh).onclick = () => act(() => api("fs.reveal", { path: f.path }), L("📍 Shown in Explorer", "📍 Показано в проводнике"));
    $("#sFolder", sh).onclick = () => { closeSheet(); go("files", { path: f.parent }); };
    $("#sDel", sh).onclick = async () => {
      if (!await confirmBox(L(`Move “${f.name}” to the Recycle Bin?`, `Удалить «${f.name}» в корзину?`))) return;
      const ok = await act(() => api("fs.trash", { path: f.path }), L("🗑 Moved to the Recycle Bin", "🗑 Перемещено в корзину"));
      if (ok !== undefined) { closeSheet(); if (current.name === "files") rerender(); }
    };
  });
}

function pickUpload(folder) {
  const input = $("#fileInput");
  input.value = "";
  input.onchange = () => {
    if (!input.files.length) return;
    const fd = new FormData();
    fd.append("folder", folder || "");
    for (const f of input.files) fd.append("file", f, f.name);
    const xhr = new XMLHttpRequest();
    const prog = $("#upProg");
    xhr.open("POST", "api/upload");
    xhr.setRequestHeader("X-Init-Data", INIT);
    xhr.setRequestHeader("X-Lang", LANG);
    xhr.upload.onprogress = e => { if (prog && e.lengthComputable) { prog.classList.remove("hidden"); prog.firstElementChild.style.width = (100 * e.loaded / e.total) + "%"; } };
    xhr.onload = () => {
      if (prog) prog.classList.add("hidden");
      if (xhr.status === 401 || xhr.status === 403) return showGate("sign");
      if (xhr.status === 413) return fail(new Error(L("Too big: up to 95 MB per upload.", "Слишком большой файл: до 95 МБ за раз.")));
      try {
        const j = JSON.parse(xhr.responseText);
        if (!j.ok) throw new Error(j.error);
        haptic("success"); toast(L(`✅ Saved on the PC: ${j.data.saved.length}`, `✅ Сохранено на ПК: ${j.data.saved.length}`));
        if (current.name === "files") rerender();
      } catch (e) { fail(e); }
    };
    xhr.onerror = () => { if (prog) prog.classList.add("hidden"); fail(new Error(L("Upload failed.", "Загрузка не удалась."))); };
    toast(L("📤 Uploading…", "📤 Загружаю…"));
    xhr.send(fd);
  };
  input.click();
}

// ------------------------------------------------------------------ поиск
VIEWS.search = {
  title: () => L("Search", "Поиск"),
  sub: p => p.scope ? "SCOPE: " + p.scope : L("ALL DRIVES", "ВСЕ ДИСКИ"),
  render(root, p) {
    root.innerHTML = `
      <section class="panel"><div class="p-title"><span>${L("Find files", "Поиск файлов")}</span><em>${p.scope ? "LOCAL" : "GLOBAL"}</em></div>
        <div class="row"><input class="input" id="q" placeholder="${L("report, *.pdf, IMG_*.jpg", "отчёт, *.pdf, IMG_*.jpg")}" spellcheck="false" value="${esc(p.q || "")}">
          <button class="btn primary" id="go" style="flex:none;min-width:56px">🔎</button></div>
        <div class="note" style="margin-top:8px">${p.scope ? L("In: ", "В папке: ") + `<span class="mono">${esc(p.scope)}</span>` : L("Your folders first, then all drives. Up to 45 s.", "Сначала ваши папки, потом все диски. До 45 с.")}</div>
      </section>
      <div id="state"></div>
      <section class="panel hidden" id="resBox" style="padding-top:6px"><div class="list" id="res"></div></section>`;
    let job = null, items = [];
    const run = async () => {
      const q = $("#q").value.trim(); if (!q) return;
      p.q = q;
      if (job) api("search.stop", { id: job }).catch(() => {});
      clearTimers(); haptic();
      $("#state").innerHTML = `<section class="panel"><div class="scan"></div><div class="kv" style="margin-top:10px"><span id="st">${L("Searching…", "Ищу…")}</span>
        <button class="btn tiny" id="stop">⏹ ${L("Stop", "Стоп")}</button></div></section>`;
      $("#stop").onclick = () => job && api("search.stop", { id: job });
      try { job = (await api("search.start", { query: q, scope: p.scope || "" })).id; } catch (e) { $("#state").innerHTML = ""; return fail(e); }
      const poll = async () => {
        let r; try { r = await api("search.poll", { id: job }); } catch (e) { clearTimers(); return fail(e); }
        items = r.items;
        $("#resBox").classList.toggle("hidden", !items.length);
        $("#res").innerHTML = items.map((it, i) => itemHtml({ ico: it.icon, name: it.name, meta: it.parent, data: `data-i="${i}"`, chev: it.dir })).join("");
        if (r.done) {
          clearTimers();
          $("#state").innerHTML = `<div class="note" style="text-align:center">${items.length
            ? L(`Found: ${items.length}`, `Найдено: ${items.length}`) + (items.length >= r.limit ? L(" (first 40, refine the query)", " (первые 40 — уточните запрос)") : "")
            : L("Nothing found. Try a shorter part of the name or a mask like *report*.", "Ничего не найдено. Попробуйте часть имени покороче или маску *отчет*.")}</div>`;
          haptic(items.length ? "success" : "warning");
        } else {
          $("#st").textContent = L(`Folders: ${r.scanned} · found: ${items.length}`, `Папок: ${r.scanned} · найдено: ${items.length}`);
        }
      };
      every(poll, 800);
    };
    $("#go", root).onclick = run;
    $("#q", root).addEventListener("keydown", e => { if (e.key === "Enter") run(); });
    $("#res", root).addEventListener("click", e => {
      const el = e.target.closest("[data-i]"); if (!el) return;
      const it = items[+el.dataset.i]; it.dir ? go("files", { path: it.path }) : fileSheet(it.path);
    });
    if (p.q) run(); else setTimeout(() => $("#q") && $("#q").focus(), 250);
  },
  leave() {},
};

// ------------------------------------------------------------------ экран
VIEWS.screen = {
  title: () => L("Screen", "Экран"),
  sub: () => "LIVE VIEW",
  render(root) {
    let mode = sessionStorage.getItem("screen_mode") || "view", auto = false, zoom = 1, url = null, busy = false;
    let mon = +(localStorage.getItem("screen_mon") ?? 0);
    root.innerHTML = `
      <div class="seg hidden" id="mons"></div>
      <div class="seg" id="mode"><button data-m="view">👁 ${L("View", "Смотреть")}</button><button data-m="ctrl">👆 ${L("Control", "Управлять")}</button></div>
      <div class="screen-wrap loading" id="wrap"><img id="shot" alt=""></div>
      <div class="note" id="hint"></div>
      <div class="grid4">
        <button class="btn" id="refresh">🔄</button>
        <button class="btn" id="auto">⏱ ${L("Auto", "Авто")}</button>
        <button class="btn" id="zoom">🔍 1×</button>
        <button class="btn" id="send">📎 PNG</button>
      </div>
      <div class="grid3">
        <button class="btn" data-k="win_d">${L("Desktop", "Рабочий стол")}</button>
        <button class="btn" data-k="alt_tab">Alt+Tab</button>
        <button class="btn" data-k="enter">Enter</button>
      </div>`;
    const img = $("#shot", root), wrap = $("#wrap", root);
    const setMode = m => {
      mode = m; sessionStorage.setItem("screen_mode", m);
      $$("#mode button").forEach(b => b.classList.toggle("on", b.dataset.m === m));
      wrap.classList.toggle("ctrl", m === "ctrl");
      $("#hint").textContent = m === "ctrl"
        ? L("Tap = click · double tap = double click · hold = right click", "Касание — клик · двойное — двойной клик · удержание — правый клик")
        : L("Switch to Control to click on the screenshot.", "Включите «Управлять», чтобы кликать по снимку.");
    };
    const load = async () => {
      if (busy) return; busy = true; wrap.classList.add("loading");
      try {
        const b = await apiBlob("screen", { monitor: mon });
        const u = URL.createObjectURL(b);
        img.onload = () => { if (url) URL.revokeObjectURL(url); url = u; };
        img.src = u;
      } catch (e) { fail(e); } finally { busy = false; wrap.classList.remove("loading"); }
    };
    setMode(mode);
    api("screen.monitors").then(list => {
      if (list.length < 2) { mon = -1; load(); return; }
      if (mon >= list.length) mon = 0;
      const box = $("#mons");
      box.classList.remove("hidden");
      box.innerHTML = list.map((m, i) => `<button data-i="${i}">${i + 1}${m.primary ? "★" : ""} <span class="small">${m.width}×${m.height}</span></button>`).join("")
        + `<button data-i="-1">${L("All", "Все")}</button>`;
      const mark = () => $$("#mons button").forEach(b => b.classList.toggle("on", +b.dataset.i === mon));
      $$("#mons button").forEach(b => b.onclick = () => { haptic(); mon = +b.dataset.i; localStorage.setItem("screen_mon", mon); mark(); load(); });
      mark(); load();
    }).catch(e => { fail(e); load(); });
    $$("#mode button", root).forEach(b => b.onclick = () => { haptic(); setMode(b.dataset.m); });
    $("#refresh", root).onclick = () => { haptic(); load(); };
    $("#auto", root).onclick = e => {
      auto = !auto; e.currentTarget.classList.toggle("on", auto); clearTimers();
      if (auto) every(load, 2000);
    };
    $("#zoom", root).onclick = e => {
      zoom = zoom === 1 ? 2 : zoom === 2 ? 3 : 1; e.currentTarget.textContent = `🔍 ${zoom}×`;
      img.style.width = (zoom * 100) + "%";
    };
    $("#send", root).onclick = () => act(() => api("screen.send"), L("📎 Full screenshot sent to the chat", "📎 Полный снимок отправлен в чат"));
    $$("[data-k]", root).forEach(b => b.onclick = () => act(() => api("keys.press", { id: b.dataset.k })).then(() => setTimeout(load, 500)));

    // клики по снимку
    let pressT = null, lastTap = 0, startXY = null, longFired = false, singleT = null;
    const frac = (cx, cy) => { const r = img.getBoundingClientRect(); return [(cx - r.left) / r.width, (cy - r.top) / r.height, cx - r.left, cy - r.top]; };
    const mark = (x, y, right) => { const m = document.createElement("div"); m.className = "tap-mark" + (right ? " right" : "");
      m.style.left = x + "px"; m.style.top = y + "px"; wrap.appendChild(m); setTimeout(() => m.remove(), 650); };
    const click = async (cx, cy, button, double) => {
      const [x, y, px, py] = frac(cx, cy);
      if (x < 0 || x > 1 || y < 0 || y > 1) return;
      mark(px + wrap.scrollLeft, py + wrap.scrollTop, button === "right");
      haptic(button === "right" ? "medium" : "light");
      try { await api("screen.tap", { x, y, button, double, monitor: mon }); setTimeout(load, 450); } catch (e) { fail(e); }
    };
    img.addEventListener("pointerdown", e => {
      if (mode !== "ctrl") return;
      startXY = [e.clientX, e.clientY]; longFired = false;
      pressT = setTimeout(() => { longFired = true; click(e.clientX, e.clientY, "right", false); }, 550);
    });
    const cancelPress = () => { clearTimeout(pressT); };
    img.addEventListener("pointermove", e => { if (startXY && Math.hypot(e.clientX - startXY[0], e.clientY - startXY[1]) > 10) { cancelPress(); startXY = null; } });
    img.addEventListener("pointercancel", () => { cancelPress(); startXY = null; });
    img.addEventListener("pointerup", e => {
      if (mode !== "ctrl" || !startXY) return;
      cancelPress(); startXY = null;
      if (longFired) return;
      const now = Date.now(), cx = e.clientX, cy = e.clientY;
      if (now - lastTap < 320) { clearTimeout(singleT); lastTap = 0; click(cx, cy, "left", true); return; }
      lastTap = now;
      singleT = setTimeout(() => click(cx, cy, "left", false), 300);
    });
    img.addEventListener("contextmenu", e => e.preventDefault());
    this._cleanup = () => { if (url) URL.revokeObjectURL(url); };
  },
  leave() { this._cleanup && this._cleanup(); },
};

// ------------------------------------------------------------------ тачпад
VIEWS.pad = {
  title: () => L("Touchpad", "Тачпад"),
  sub: () => "POINTER CONTROL",
  render(root) {
    let sens = +(localStorage.getItem("pad_sens") || 2);
    root.innerHTML = `
      <div class="pad-wrap">
        <div class="pad" id="pad"><div class="pad-dot" id="dot"></div><div class="pad-hint">${L("DRAG · TAP = CLICK · 2 FINGERS = RIGHT", "ВЕДИТЕ · КАСАНИЕ = КЛИК · 2 ПАЛЬЦА = ПКМ")}</div></div>
        <div class="scroll-strip" id="strip"><span>${L("SCROLL", "ПРОКРУТКА")}</span></div>
      </div>
      <div class="grid3">
        <button class="btn big" id="lb">${L("LEFT", "ЛЕВАЯ")}</button>
        <button class="btn big" id="db">2×</button>
        <button class="btn big" id="rb">${L("RIGHT", "ПРАВАЯ")}</button>
      </div>
      <div class="p-title" style="margin:4px 0 0"><span>${L("Sensitivity", "Чувствительность")}</span></div>
      <div class="seg" id="sens">${[1, 2, 3, 5].map(v => `<button data-v="${v}">${v}×</button>`).join("")}</div>
      <div class="grid2"><button class="btn" id="center">⊙ ${L("Centre cursor", "Курсор в центр")}</button>
        <button class="btn" id="toScreen">🖥 ${L("Screen", "Экран")}</button></div>`;
    const pad = $("#pad", root), dot = $("#dot", root);
    const setSens = v => { sens = v; localStorage.setItem("pad_sens", v); $$("#sens button").forEach(b => b.classList.toggle("on", +b.dataset.v === v)); };
    setSens(sens);
    $$("#sens button", root).forEach(b => b.onclick = () => { haptic(); setSens(+b.dataset.v); });

    // Движения копятся и отправляются пачкой, пока предыдущий запрос не вернулся
    let acc = [0, 0], inflight = false;
    const flush = async () => {
      if (inflight || (Math.abs(acc[0]) < 1 && Math.abs(acc[1]) < 1)) return;
      const [dx, dy] = acc; acc = [0, 0]; inflight = true;
      try { await api("mouse.move", { dx, dy }); } catch (e) { fail(e); } finally { inflight = false; }
    };
    every(flush, 35);

    const pointers = new Map();
    let start = null, moved = 0, maxTouches = 0;
    pad.addEventListener("pointerdown", e => {
      pad.setPointerCapture(e.pointerId);
      pointers.set(e.pointerId, [e.clientX, e.clientY]);
      maxTouches = Math.max(maxTouches, pointers.size);
      if (pointers.size === 1) { start = Date.now(); moved = 0; }
      const r = pad.getBoundingClientRect(); dot.style.left = (e.clientX - r.left) + "px"; dot.style.top = (e.clientY - r.top) + "px";
      pad.classList.add("active");
    });
    pad.addEventListener("pointermove", e => {
      const prev = pointers.get(e.pointerId); if (!prev) return;
      const dx = e.clientX - prev[0], dy = e.clientY - prev[1];
      pointers.set(e.pointerId, [e.clientX, e.clientY]);
      const r = pad.getBoundingClientRect(); dot.style.left = (e.clientX - r.left) + "px"; dot.style.top = (e.clientY - r.top) + "px";
      moved += Math.abs(dx) + Math.abs(dy);
      if (pointers.size === 1) {
        // ускорение: быстрые движения уходят дальше
        const speed = Math.hypot(dx, dy), k = sens * (speed > 12 ? 2 : speed > 5 ? 1.4 : 1);
        acc[0] += dx * k; acc[1] += dy * k;
      }
    });
    const up = e => {
      pointers.delete(e.pointerId);
      if (pointers.size) return;
      pad.classList.remove("active");
      if (Date.now() - start < 250 && moved < 12) {
        const right = maxTouches >= 2;
        haptic(right ? "medium" : "light");
        api("mouse.click", { button: right ? "right" : "left" }).catch(fail);
      }
      maxTouches = 0;
    };
    pad.addEventListener("pointerup", up); pad.addEventListener("pointercancel", up);

    const strip = $("#strip", root); let sy = null, sacc = 0;
    strip.addEventListener("pointerdown", e => { strip.setPointerCapture(e.pointerId); sy = e.clientY; });
    strip.addEventListener("pointermove", e => {
      if (sy === null) return;
      sacc += (sy - e.clientY); sy = e.clientY;
      const steps = Math.trunc(sacc / 18);
      if (steps) { sacc -= steps * 18; api("mouse.scroll", { amount: steps * 2 }).catch(fail); haptic("light"); }
    });
    strip.addEventListener("pointerup", () => { sy = null; sacc = 0; });

    $("#lb", root).onclick = () => { haptic(); api("mouse.click", { button: "left" }).catch(fail); };
    $("#rb", root).onclick = () => { haptic("medium"); api("mouse.click", { button: "right" }).catch(fail); };
    $("#db", root).onclick = () => { haptic(); api("mouse.click", { button: "left", double: true }).catch(fail); };
    $("#center", root).onclick = () => act(() => api("mouse.center"));
    $("#toScreen", root).onclick = () => go("screen");
  },
};

// ------------------------------------------------------------------ клавиатура
const KEY_LAYOUT = [
  ["alt_tab", "win_d", "win"], ["enter", "esc", "space"], ["backspace", "lang", "taskmgr"],
  ["copy", "paste", "undo"], ["select_all", "new_tab", "close_tab"], ["f5", "f11", "alt_f4"],
];
VIEWS.keys = {
  title: () => L("Keyboard", "Клавиатура"),
  sub: () => "INPUT",
  async render(root) {
    root.innerHTML = `
      <section class="panel"><div class="p-title"><span>${L("Type on PC", "Напечатать на ПК")}</span><em>TEXT</em></div>
        <textarea class="input" id="txt" placeholder="${L("Text goes to the active window…", "Текст уйдёт в активное окно…")}"></textarea>
        <div class="grid2" style="margin-top:8px"><button class="btn primary" id="type">✍️ ${L("Type", "Напечатать")}</button>
          <button class="btn" id="typeEnter">↵ ${L("Type + Enter", "Напечатать + Enter")}</button></div></section>
      <section class="panel"><div class="p-title"><span>${L("Hotkeys", "Горячие клавиши")}</span><em>KEYS</em></div><div id="hk">${loader()}</div></section>
      <section class="panel"><div class="p-title"><span>${L("Arrows & media", "Стрелки и медиа")}</span></div>
        <div class="grid3" id="arrows"></div></section>`;
    const send = async enter => {
      const t = $("#txt").value; if (!t) return;
      const ok = await act(() => api("keys.type", { text: t, enter }), L("✅ Typed on the PC", "✅ Напечатано на ПК"));
      if (ok !== undefined) $("#txt").value = "";
    };
    $("#type", root).onclick = () => send(false);
    $("#typeEnter", root).onclick = () => send(true);
    let keys;
    try { keys = await api("keys.list"); } catch (e) { return fail(e); }
    const lbl = Object.fromEntries(keys.map(k => [k.id, k.label]));
    const kbtn = id => `<button class="btn" data-k="${id}">${esc(lbl[id] || id)}</button>`;
    $("#hk").innerHTML = `<div class="grid3">${KEY_LAYOUT.flat().map(kbtn).join("")}</div>`;
    $("#arrows").innerHTML = ["prev", "up", "next", "left", "down", "right", "play"].map(kbtn).join("");
    root.addEventListener("click", e => {
      const b = e.target.closest("[data-k]"); if (!b) return;
      haptic(); api("keys.press", { id: b.dataset.k }).then(() => toast("⌨️ " + b.textContent)).catch(fail);
    });
  },
};

// ------------------------------------------------------------------ звук
VIEWS.sound = {
  title: () => L("Sound", "Звук"),
  sub: () => "AUDIO",
  async render(root) {
    root.innerHTML = loader();
    let s;
    try { s = await api("sound.get"); } catch (e) { root.innerHTML = `<div class="err-box">${L("Cannot access the audio device.", "Нет доступа к аудиоустройству.")}</div>`; return fail(e); }
    root.innerHTML = `
      <section class="panel"><div class="p-title"><span>${L("Volume", "Громкость")}</span><em id="mut"></em></div>
        <div class="vol-num"><span id="vn">0</span><small>%</small></div>
        <input type="range" class="slider" id="vol" min="0" max="100" step="1">
        <div class="grid4" style="margin-top:6px">${[0, 25, 50, 75].map(v => `<button class="btn" data-v="${v}">${v}</button>`).join("")}</div>
        <div class="grid2" style="margin-top:8px"><button class="btn" data-v="100">100</button><button class="btn" id="mute"></button></div></section>
      <section class="panel"><div class="p-title"><span>${L("Media", "Медиа")}</span></div>
        <div class="grid3"><button class="btn big" data-k="prev">⏮</button><button class="btn big" data-k="play">⏯</button><button class="btn big" data-k="next">⏭</button></div></section>`;
    const show = st => {
      $("#vn").textContent = st.volume; $("#vol").value = st.volume;
      $("#mut").textContent = st.muted ? L("MUTED", "ВЫКЛ") : "ON";
      $("#mute").textContent = st.muted ? "🔈 " + L("Unmute", "Включить") : "🔇 " + L("Mute", "Выключить");
      $("#mute").classList.toggle("on", st.muted);
    };
    show(s);
    const setVol = debounce(v => api("sound.set", { volume: v }).then(show).catch(fail), 120);
    $("#vol", root).addEventListener("input", e => { $("#vn").textContent = e.target.value; setVol(+e.target.value); });
    $$("[data-v]", root).forEach(b => b.onclick = () => { haptic(); api("sound.set", { volume: +b.dataset.v }).then(show).catch(fail); });
    $("#mute", root).onclick = () => { haptic(); api("sound.mute").then(show).catch(fail); };
    $$("[data-k]", root).forEach(b => b.onclick = () => { haptic(); api("keys.press", { id: b.dataset.k }).catch(fail); });
  },
};

// ------------------------------------------------------------------ питание
VIEWS.power = {
  title: () => L("Power", "Питание"),
  sub: () => "PROTOCOLS",
  render(root) {
    const A = [
      ["lock", "🔒", L("Lock", "Заблокировать"), ""],
      ["monitor", "🖥", L("Screen off", "Погасить экран"), ""],
      ["sleep", "🌙", L("Sleep", "Сон"), L("The computer will sleep and stay offline until it wakes up.", "Компьютер уснёт и будет недоступен до пробуждения.")],
      ["restart", "🔄", L("Restart", "Перезагрузка"), L("The computer will restart. J.A.R.V.I.S. comes back if it is in autostart.", "Компьютер перезагрузится. J.A.R.V.I.S. вернётся, если он в автозагрузке.")],
      ["shutdown", "⏻", L("Shut down", "Выключить"), L("The computer will shut down and remote access will be lost.", "Компьютер выключится, и удалённый доступ пропадёт.")],
    ];
    root.innerHTML = `
      <section class="panel"><div class="p-title"><span>${L("Actions", "Действия")}</span><em>POWER</em></div>
        <div class="list">${A.map(([id, ico, name, warn]) => itemHtml({ ico, name, meta: warn ? L("asks for confirmation", "с подтверждением") : "", data: `data-a="${id}"` })).join("")}</div></section>
      <section class="panel"><div class="p-title"><span>${L("Shutdown timer", "Таймер выключения")}</span><em>TIMER</em></div>
        <div class="grid4">${[15, 30, 60, 120].map(m => `<button class="btn" data-t="t${m}">${m < 60 ? m + L(" min", " мин") : m / 60 + L(" h", " ч")}</button>`).join("")}</div>
        <button class="btn" style="width:100%;margin-top:8px" id="cancel">✖ ${L("Cancel timer", "Отменить таймер")}</button></section>`;
    root.addEventListener("click", async e => {
      const a = e.target.closest("[data-a]");
      if (a) {
        const [id, , name, warn] = A.find(x => x[0] === a.dataset.a);
        if (warn && !await confirmBox(`${name}?\n\n${warn}`)) return;
        act(() => api("power", { action: id }), "⚡ " + name);
      }
      const t = e.target.closest("[data-t]");
      if (t) act(() => api("power", { action: t.dataset.t }), L(`⏲ Shutting down in ${t.textContent}`, `⏲ Выключение через ${t.textContent}`));
    });
    $("#cancel", root).onclick = async () => {
      const ok = await act(() => api("power", { action: "cancel" }));
      if (ok !== undefined) toast(ok ? L("✖ Timer cancelled", "✖ Таймер отменён") : L("No active timer", "Активного таймера нет"));
    };
  },
};

// ------------------------------------------------------------------ буфер обмена
VIEWS.clip = {
  title: () => L("Clipboard", "Буфер обмена"),
  sub: () => "PC CLIPBOARD",
  render(root) {
    root.innerHTML = `
      <section class="panel"><div class="p-title"><span>${L("PC clipboard", "Буфер ПК")}</span><em id="len"></em></div>
        <textarea class="input" id="clip" style="min-height:180px" placeholder="${L("No text on the clipboard.", "В буфере нет текста.")}"></textarea>
        <div class="grid2" style="margin-top:8px">
          <button class="btn" id="reload">🔄 ${L("Read from PC", "Прочитать с ПК")}</button>
          <button class="btn primary" id="set">✏️ ${L("Write to PC", "Записать на ПК")}</button>
          <button class="btn" id="paste">📋 ${L("Write + Ctrl+V", "Записать + Ctrl+V")}</button>
          <button class="btn" id="copy">📱 ${L("Copy to phone", "Копировать на телефон")}</button>
        </div>
        <button class="btn" style="width:100%;margin-top:8px" id="file">📄 ${L("Send to the chat as a file", "Отправить в чат файлом")}</button></section>`;
    const load = async () => {
      try { const r = await api("clip.get"); $("#clip").value = r.text; $("#len").textContent = r.text.length + L(" chars", " симв."); } catch (e) { fail(e); }
    };
    load();
    $("#reload", root).onclick = () => { haptic(); load(); };
    $("#set", root).onclick = () => act(() => api("clip.set", { text: $("#clip").value }), L("📋 Copied to the PC clipboard", "📋 Записано в буфер ПК"));
    $("#paste", root).onclick = () => act(async () => { await api("clip.set", { text: $("#clip").value }); await api("keys.press", { id: "paste" }); },
      L("📋 Pasted on the PC", "📋 Вставлено на ПК"));
    $("#copy", root).onclick = async () => {
      try { await navigator.clipboard.writeText($("#clip").value); haptic("success"); toast(L("📱 Copied", "📱 Скопировано")); }
      catch (_) { $("#clip").select(); toast(L("Selected: copy it with your phone's menu", "Текст выделен — скопируйте через меню телефона")); }
    };
    $("#file", root).onclick = () => act(() => api("clip.send"), L("📄 Sent to the chat", "📄 Отправлено в чат"));
  },
};

// ------------------------------------------------------------------ процессы
VIEWS.procs = {
  title: () => L("Processes", "Процессы"),
  sub: () => "TASK MANAGER",
  render(root) {
    root.innerHTML = `<div class="row"><input class="input" id="f" placeholder="${L("Filter…", "Фильтр…")}" spellcheck="false">
      <button class="btn" id="r" style="flex:none;min-width:50px">🔄</button></div><div id="box">${loader()}</div>`;
    let data = null;
    const draw = () => {
      if (!data) return;
      const q = $("#f").value.trim().toLowerCase();
      const list = data.items.filter(i => !q || i.name.toLowerCase().includes(q));
      $("#box").innerHTML = `<section class="panel" style="padding-top:8px"><div class="kv" style="margin-bottom:4px"><span>${L("Apps", "Программ")}: ${data.items.length}</span><b>RAM ${esc(data.total)}</b></div>
        <div class="list">${list.map(i => `<div class="item" data-n="${esc(i.name)}"><div class="body"><div class="name">${esc(i.name.replace(/\.exe$/i, ""))}${i.count > 1 ? ` <span class="muted">×${i.count}</span>` : ""}</div>
        <div class="share"><i style="width:${Math.min(100, i.share * 3)}%"></i></div></div><div class="side">${esc(i.mem)}</div><div class="chev">›</div></div>`).join("")}</div></section>`;
    };
    const load = async () => { try { data = await api("procs.list"); draw(); } catch (e) { fail(e); } };
    load();
    $("#f", root).addEventListener("input", debounce(draw, 120));
    $("#r", root).onclick = () => { haptic(); load(); };
    root.addEventListener("click", async e => {
      const it = e.target.closest("[data-n]"); if (!it) return;
      const name = it.dataset.n; haptic();
      openSheet(loader());
      let p; try { p = await api("procs.info", { name }); } catch (er) { closeSheet(); return fail(er); }
      openSheet(`<div class="sheet-head"><div class="ico">⚙️</div><div><div class="name">${esc(p.name)}</div></div></div>
        <div class="kv"><span>${L("Processes", "Процессов")}</span><b>${p.count}</b></div>
        <div class="kv"><span>${L("Memory", "Память")}</span><b>${esc(p.mem)}</b></div>
        <div class="kv"><span>CPU</span><b>${p.cpu}%</b></div>
        <button class="btn danger big" id="kill">✖ ${L("End task", "Завершить")}</button>`, sh => {
        $("#kill", sh).onclick = async () => {
          if (!await confirmBox(L(`End ${p.name}? Unsaved work in it will be lost.`, `Завершить ${p.name}? Несохранённые данные в нём пропадут.`))) return;
          const r = await act(() => api("procs.kill", { name }));
          if (r) { toast(L(`✖ Ended: ${r.ok}`, `✖ Завершено: ${r.ok}`) + (r.fail ? L(`, access denied: ${r.fail}`, `, без прав: ${r.fail}`) : ""), !!r.fail); closeSheet(); load(); }
        };
      });
    });
  },
};

// ------------------------------------------------------------------ программы
VIEWS.apps = {
  title: () => L("Apps", "Программы"),
  sub: () => "LAUNCHER",
  render(root) {
    root.innerHTML = `<input class="input" id="q" placeholder="${L("Find an app…", "Найти программу…")}" spellcheck="false">
      <div class="note">${L("⭐ = your own shortcuts", "⭐ — ваши ярлыки")}</div><div id="box">${loader()}</div>`;
    let items = [];
    const load = async q => {
      try { items = await api("apps.list", { query: q || "" }); } catch (e) { return fail(e); }
      $("#box").innerHTML = `<section class="panel" style="padding-top:6px"><div class="list">${items.length ? items.slice(0, 300).map((a, i) =>
        itemHtml({ ico: a.pinned ? "⭐" : "▫️", name: a.name, data: `data-i="${i}"`, chev: false, side: "▶" })).join("") : `<div class="empty">${L("Nothing found.", "Ничего не найдено.")}</div>`}</div></section>`;
    };
    load("");
    $("#q", root).addEventListener("input", debounce(e => load(e.target.value.trim()), 250));
    root.addEventListener("click", e => {
      const it = e.target.closest("[data-i]"); if (!it) return;
      const a = items[+it.dataset.i];
      act(() => api("apps.launch", { path: a.path }), "🚀 " + a.name);
    });
  },
};

// ------------------------------------------------------------------ команды Jarvis
VIEWS.cmds = {
  title: () => L("Jarvis commands", "Команды Jarvis"),
  sub: () => "VOICE ASSISTANT",
  async render(root) {
    root.innerHTML = loader();
    let d; try { d = await api("cmds.list"); } catch (e) { return fail(e); }
    root.innerHTML = (d.groups.length ? d.groups.map((g, gi) => `<section class="panel"><div class="p-title"><span>${esc(g.name)}</span><em>${g.items.length}</em></div>
        <div class="grid2">${g.items.map((c, ci) => `<button class="btn" data-g="${gi}" data-c="${ci}">${esc(c.label)}</button>`).join("")}</div></section>`).join("")
      : `<div class="warn-box">${L("No commands found.", "Команды не найдены.")}</div>`);
    root.addEventListener("click", e => {
      const b = e.target.closest("[data-c]"); if (!b) return;
      const c = d.groups[+b.dataset.g].items[+b.dataset.c];
      act(() => api("cmds.run", { path: c.path }), "✅ " + c.label);
    });
  },
};

// ------------------------------------------------------------------ фильмы
VIEWS.film = {
  title: () => L("Movies", "Фильмы"),
  sub: () => "CINEMA",
  render(root) {
    root.innerHTML = `<section class="panel"><div class="p-title"><span>${L("Find a movie or series", "Найти фильм или сериал")}</span></div>
      <div class="row"><input class="input" id="q" placeholder="${L("Title…", "Название…")}"><button class="btn primary" id="go" style="flex:none;min-width:56px">🔎</button></div></section>
      <div id="res"></div>`;
    const run = async () => {
      const q = $("#q").value.trim(); if (!q) return;
      let r; try { r = await api("film", { query: q }); } catch (e) { return fail(e); }
      $("#res").innerHTML = `<section class="panel"><div class="p-title"><span>🎬 ${esc(q)}</span></div>
        <div class="grid2"><button class="btn primary" id="site">🎬 ${esc(r.site)}</button><button class="btn" id="tr">▶ ${L("Trailer", "Трейлер")}</button></div>
        <button class="btn" style="width:100%;margin-top:8px" id="pc">🖥 ${L(`Open ${r.site} on PC`, `Открыть ${r.site} на ПК`)}</button></section>`;
      $("#site").onclick = () => openLink(r.url);
      $("#tr").onclick = () => openLink(r.trailer);
      $("#pc").onclick = () => act(() => api("url.open", { url: r.url }), L("🖥 Opened on the PC", "🖥 Открыто на ПК"));
    };
    $("#go", root).onclick = run;
    $("#q", root).addEventListener("keydown", e => { if (e.key === "Enter") run(); });
  },
};

// ------------------------------------------------------------------ настройки
VIEWS.settings = {
  title: () => L("Settings", "Настройки"),
  sub: () => "CONFIG",
  render(root) {
    root.innerHTML = `
      <section class="panel"><div class="p-title"><span>${L("Language", "Язык")}</span><em>PANEL</em></div>
        <div class="seg" id="lg"><button data-l="en">English</button><button data-l="ru">Русский</button></div></section>
      <section class="panel"><div class="p-title"><span>${L("Explorer", "Проводник")}</span></div>
        <label class="switch"><span>${L("Show hidden and system files", "Показывать скрытые и системные файлы")}</span><input type="checkbox" id="hid"><i></i></label></section>
      <section class="panel"><div class="p-title"><span>${L("Open a link on the PC", "Открыть ссылку на ПК")}</span></div>
        <div class="row"><input class="input" id="url" placeholder="https://…" spellcheck="false"><button class="btn" id="og" style="flex:none">→</button></div></section>
      <div class="note">${L("The bot and access to this panel are set up in Jarvis on the PC.", "Бот и доступ к этой панели настраиваются в Джарвисе на ПК.")}</div>
      <div class="note mono" id="ver"></div>`;
    $$("#lg button", root).forEach(b => { b.classList.toggle("on", b.dataset.l === LANG); b.onclick = () => setLang(b.dataset.l); });
    $("#hid", root).checked = SHOW_HIDDEN;
    $("#hid", root).onchange = e => api("settings.set", { show_hidden: e.target.checked }).then(r => { SHOW_HIDDEN = r.show_hidden; haptic("success"); }).catch(fail);
    $("#og", root).onclick = () => { const u = $("#url").value.trim(); if (u) act(() => api("url.open", { url: u }), L("🌐 Opened on the PC", "🌐 Открыто на ПК")); };
    api("dash").then(d => { $("#ver").textContent = `J.A.R.V.I.S. Remote v${d.version} · @${d.bot}`; }).catch(() => {});
  },
};

// ================================================================== доступ запрещён
function showGate(kind) {
  clearTimers(); closeSheet();
  $("#backBtn").classList.add("hidden");
  $("#title").textContent = L("ACCESS DENIED", "ДОСТУП ЗАКРЫТ");
  $("#subtitle").textContent = "SECURITY";
  const outside = !INIT;
  $("#view").innerHTML = `<div class="gate"><div class="big-ico">🛡</div>
    <h2>${outside ? L("Open from Telegram", "Откройте из Telegram") : kind === "owner" ? L("Owner only", "Только для владельца") : L("Session expired", "Сеанс истёк")}</h2>
    <div class="note">${outside
      ? L("This panel works only inside your J.A.R.V.I.S. bot in Telegram.", "Эта панель работает только внутри вашего бота J.A.R.V.I.S. в Telegram.")
      : kind === "owner"
        ? L("This computer is linked to another Telegram account.", "Этот компьютер привязан к другому аккаунту Telegram.")
        : L("Close the panel and open it again from the bot.", "Закройте панель и откройте её заново из бота.")}</div>
    ${tg && tg.close ? `<button class="btn" id="closeApp">${L("Close", "Закрыть")}</button>` : ""}</div>`;
  const c = $("#closeApp"); if (c) c.onclick = () => tg.close();
}

// ================================================================== запуск
function boot() {
  if (tg) {
    try {
      tg.ready(); tg.expand();
      tg.setHeaderColor && tg.setHeaderColor("#03070c");
      tg.setBackgroundColor && tg.setBackgroundColor("#03070c");
      tg.setBottomBarColor && tg.setBottomBarColor("#03070c");
      tg.disableVerticalSwipes && tg.disableVerticalSwipes();
      tg.BackButton && tg.BackButton.onClick(back);
    } catch (_) {}
  }
  document.documentElement.lang = LANG;
  $$("#langSwitch button").forEach(b => { b.classList.toggle("active", b.dataset.lang === LANG); b.onclick = () => setLang(b.dataset.lang); });
  $("#backBtn").onclick = back;
  $("#sheetBackdrop").onclick = closeSheet;
  document.body.classList.remove("booting");
  if (!INIT) return showGate("outside");
  render("home", {});
}
boot();
