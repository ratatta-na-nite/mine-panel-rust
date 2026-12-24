"use strict";

const terminal = (() => {
  const log = byId("logs");
  const search = byId("logSearch");
  const level = byId("logLevel");
  const follow = byId("follow");
  const state = byId("logState");
  const line = byId("command").elements.line;
  const note = byId("consoleMessage");
  const message = byId("announcement");
  const quick = byId("quickCommand");
  const history = [];
  let index = 0, draft = "", source, selected, text = "", revision = 0;

  function render() {
    const term = search.value.toLowerCase();
    const rows = text.split(/\r?\n/).filter(row => row.toLowerCase().includes(term)
      && (!level.value || row.includes("/" + level.value + "]") || row.includes("[" + level.value + "]")));
    const visible = rows.join("\n");
    const scroll = log.scrollTop;
    log.textContent = !text ? "Aguardando registros…" : visible || "Nenhuma linha encontrada.";
    byId("downloadLogs").disabled = !visible;
    log.scrollTop = follow.checked ? log.scrollHeight : scroll;
  }

  function snapshot(value) {
    if (!permissions.viewLogs || !current) return;
    // Both Docker snapshots and SSE pass through here, before filtering and export.
    text = (value ?? "").replace(/(?:\x1b\[|\x9b|\\x1[bB]\[)[0-?]*[ -/]*[@-~]/g, "");
    render();
    if (value == null) log.textContent = "Registros indisponíveis";
  }

  function disconnect() {
    source?.close();
    source = null;
    state.textContent = "Atualização periódica · últimas 100 linhas";
  }

  function close() {
    disconnect();
    revision++;
    selected = null;
    log.textContent = note.textContent = text = draft = "";
    search.value = level.value = message.value = "";
    quick.selectedIndex = 0;
    message.hidden = follow.checked = true;
    byId("quickCommands").open = false;
    byId("filters").replaceChildren();
    byId("shortcuts").replaceChildren();
    history.length = index = 0;
  }

  function update(runtime) {
    const running = runtime === "running";
    const logs = permissions.viewLogs;
    byId("logTools").hidden = !logs;
    byId("quickCommands").hidden = !permissions.useConsole || !running;
    if (selected !== current) {
      selected = current;
      if (logs || permissions.useConsole) loadPresets();
    }
    if (!logs || !running || document.hidden || !window.EventSource) return disconnect();
    if (source) return;
    const stream = source = new EventSource("/servers/" + current.id + "/logs/stream");
    stream.onmessage = event => {
      if (source !== stream) return;
      state.textContent = "Ao vivo · últimas 100 linhas";
      snapshot(JSON.parse(event.data));
    };
    stream.onerror = () => { if (source === stream) disconnect(); };
  }

  function fill(command) {
    line.value = command;
    line.focus();
    index = history.length;
  }

  function presetControls(kind, items) {
    const filter = kind === "filter";
    const target = byId(filter ? "filters" : "shortcuts");
    const select = document.createElement("select");
    const title = filter ? "Filtros salvos" : "Atalhos salvos";
    select.setAttribute("aria-label", title);
    select.add(new Option(title, ""));
    const save = element("button", "Salvar", "secondary");
    const remove = element("button", "Excluir", "secondary");
    remove.disabled = true;
    const options = items.filter(p => p.kind === kind);
    for (const p of options) select.add(new Option(p.name, p.name));
    select.onchange = () => {
      remove.disabled = !select.value;
      const p = options.find(it => it.name === select.value);
      if (!p) return;
      if (filter) {
        search.value = p.value;
        level.value = p.level;
        render();
      } else fill(p.value);
    };
    save.onclick = () => {
      const name = prompt("Nome para salvar ou substituir", select.value)?.trim();
      if (!name) return;
      if (options.some(p => p.name === name) && !confirm("Substituir “" + name + "”?")) return;
      loadPresets({kind, name, value:filter ? search.value : line.value, level:filter ? level.value : ""});
    };
    remove.onclick = () => {
      if (select.value && confirm("Excluir “" + select.value + "”?")) loadPresets({kind, name:select.value, remove:true});
    };
    target.replaceChildren(select, save, remove);
  }

  async function loadPresets(change) {
    const ticket = ++revision;
    const path = "/servers/" + current.id + "/presets";
    note.textContent = "";
    try {
      if (change) await request(path,change);
      if (revision !== ticket) return;
      const items = await request(path);
      if (revision !== ticket) return;
      if (permissions.viewLogs) presetControls("filter",items);
      if (permissions.useConsole) presetControls("shortcut",items);
    } catch (error) {
      if (ticket === revision) note.textContent = error.message;
    }
  }

  function remember(command) {
    if (command !== history.at(-1)) history.push(command);
    if (history.length > 50) history.shift();
    index = history.length;
    draft = "";
  }

  line.onkeydown = event => {
    if (!["ArrowUp","ArrowDown"].includes(event.key) || !history.length) return;
    event.preventDefault();
    if (index === history.length) draft = line.value;
    index = Math.max(0, Math.min(history.length,index + (event.key === "ArrowUp" ? -1 : 1)));
    line.value = history[index] ?? draft;
  };
  quick.onchange = () => { message.hidden = quick.value !== "say"; };
  byId("prepare").onclick = () => {
    if (quick.value === "say" && !message.value.trim()) return message.focus();
    fill(quick.value === "say" ? "say " + message.value.trim() : quick.value);
  };
  search.oninput = level.onchange = follow.onchange = render;
  byId("downloadLogs").onclick = () => {
    if (current && permissions.viewLogs) downloadBlob(new Blob([log.textContent], {type:"text/plain"}), current.id + ".log");
  };
  window.addEventListener("pagehide", disconnect);
  return {update, close, snapshot, remember, connected: () => !!source && source.readyState === EventSource.OPEN};
})();
