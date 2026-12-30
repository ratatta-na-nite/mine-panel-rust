"use strict";

const byId = id => document.getElementById(id);
const isStopped = state => ["missing","created","exited"].includes(state);
const form = byId("access");
let setup = false;

function element(tag, text, css = "") {
  const node = document.createElement(tag);
  node.className = css;
  node.textContent = text;
  return node;
}

function entryRow(title, detail) {
  const box = element("div", "", "row entry");
  const name = element("div", "", "name");
  name.append(title, element("span", detail, "hint"));
  box.append(name);
  return box;
}

function downloadBlob(data, name) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(data);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}

function report(error) {
  byId("error").hidden = !error;
  byId("error").textContent = error?.message || "";
}

async function api(path, data, method = "POST", signal) {
  const response = await fetch(path, data instanceof Blob ? {method:"PUT",body:data} : data === undefined ? {signal} : {
    method, headers: {"Content-Type":"application/json"}, body: JSON.stringify(data)
  });
  if (response.ok && response.headers.get("content-disposition") === "attachment") return response.blob();
  const result = await response.json().catch(() => null);
  signal?.throwIfAborted();
  if (!response.ok) {
    const error = new Error(result?.message || "Não foi possível concluir a solicitação.");
    error.status = response.status;
    error.details = result;
    throw error;
  }
  return result;
}

function closeServer() {
  cancelPoll();
  byId("config").close();
  storage.close();
  terminal.close();
  maintenance.close();
  transfers.reset();
  game.close();
  discover.close();
  monitor.close();
  current = null;
}

function showLogin(initial) {
  pages.reset();
  byId("nodeDialog").close();
  byId("users").close();
  byId("audit").close();
  byId("security").close();
  closeServer();
  status = {};
  document.querySelector("main").classList.remove("open");
  byId("console").hidden = true;
  byId("logs").textContent = "";
  byId("output").textContent = "";
  byId("command").reset();
  create.hidden = true;
  setup = initial;
  byId("enrollment").hidden = true;
  form.reset();
  byId("account").textContent = "";
  byId("engine").textContent = "Consultando Docker…";
  byId("panel").hidden = true;
  byId("title").textContent = initial ? "Criar administrador" : "Entrar no painel";
  byId("description").textContent = setup
    ? "Escolha um usuário sem @, informe seu e-mail e crie uma senha de pelo menos 8 caracteres."
    : "Use sua conta local para acessar os servidores.";
  byId("identity").textContent = setup ? "Usuário" : "Usuário ou e-mail";
  byId("email").hidden = !setup;
  form.elements.email.required = setup;
  form.elements.email.disabled = !setup;
  form.elements.username.maxLength = setup ? 64 : 254;
  form.elements.password.autocomplete = setup ? "new-password" : "current-password";
  form.elements.password.minLength = setup ? 8 : 1;
  byId("loginCode").hidden = form.elements.code.disabled = true;
  byId("submit").textContent = setup ? "Criar conta e entrar" : "Entrar";
  form.hidden = false;
}

const create = byId("create");
const fields = create.elements;
let current, admin, timer, refreshing, busy = false, generation = 0;
let permissions = {}, accountPermissions = {};
let status = {};

async function request(path, data, method, signal) {
  try {
    return await api(path, data, method, signal);
  } catch (error) {
    if (error.status !== 401) throw error;
    try {
      refreshing ??= api("/auth/refresh", {}).finally(() => { refreshing = null; });
      await refreshing;
      return await api(path, data, method, signal);
    } catch (retryError) {
      if (retryError.status === 401) showLogin(false);
      throw retryError;
    }
  }
}

function describe(info) {
  if (!info) return "Sem conexão";
  if (info.state === "running") {
    return ({healthy:"Online",unhealthy:"Falha de saúde",starting:"Inicializando"})[info.health] || "Em execução";
  }
  return ({missing:"Novo",created:"Criado",exited:"Parado",restarting:"Reiniciando",paused:"Pausado",dead:"Falha"})[info.state] || info.state;
}

function controls() {
  byId("new").disabled = byId("logout").disabled = busy;
  pages.updateCards();
  if (!current) return;
  const info = status[current.id];
  const state = info?.state;
  byId("openConfig").disabled = busy;
  serverConfig.update(state);
  storage.update(state);
  game.update(state);
  monitor.update(state);
  discover.update(state);
  byId("openPacks").hidden = byId("openCatalog").hidden = !admin || current.edition !== "JAVA";
  byId("openVersion").hidden = !permissions.changeServerVersion;
  maintenance.update(state);
  byId("openAddons").hidden = !admin || current.edition !== "BEDROCK";
  byId("openExtensions").hidden = !admin || current.edition === "BEDROCK";
  byId("versionPending").textContent = !info?.versionPending ? "" : isStopped(state)
    ? "O Docker aplicará a configuração no próximo início."
    : "Configuração pendente. Use Parar e depois Iniciar para aplicar.";
  const first = state === "missing";
  const running = state === "running";
  byId("state").textContent = describe(info);
  byId("state").classList.toggle("running",running);
  byId("approval").hidden = !admin || !first;
  byId("start").disabled = busy || !(first ? byId("eula").checked : ["created","exited"].includes(state));
  byId("restart").disabled = busy || !running;
  byId("stop").disabled = busy || !(running || state === "restarting");
  byId("archive").hidden = !isStopped(state);
  byId("archive").disabled = busy;
  byId("console").hidden = !(permissions.viewLogs || permissions.useConsole) || !state || first;
  terminal.update(state);
  byId("command").hidden = !permissions.useConsole || !running;
  byId("command").querySelector("button").disabled = busy;
  pages.updateTabs();
}

function cancelPoll() {
  generation++;
  clearTimeout(timer);
  timer = null;
}

function select(server) {
  closeServer();
  current = server;
  permissions = server.permissions;
  byId("logs").hidden = !permissions.viewLogs;
  byId("openFiles").hidden = !permissions.viewServerFiles;
  const bedrock = server.edition === "BEDROCK";
  byId("packName").textContent = server.activePack ? "Modpack ativo · " + server.activePack.name + " " + server.activePack.version : "";
  byId("world").textContent = server.serverName;
  const range = bedrock ? " · UDP " + (+server.port + 1) + "–" + (+server.port + server.maxPlayers) : "";
  const address = server.localOnly ? "Host Docker 127.0.0.1:" : server.publicHost ? server.publicHost + ":" : "Porta TCP da VPS · ";
  byId("spec").textContent = (bedrock ? "Bedrock" : "Java " + (server.java?.version || "automático") + " · " + server.serverType + (server.java?.loaderVersion ? " " + server.java.loaderVersion : ""))
    + (server.installedNeoForge ? " " + server.installedNeoForge + " · CurseForge importado" : "")
    + " · " + server.minecraftVersion + " · " + server.memoryMb + " MiB · " + server.maxPlayers
    + " jogadores · " + address + server.port + range;
  byId("eula").checked = false;
  byId("command").reset();
  for (const id of ["notice","output","logs","metrics"]) byId(id).textContent = "";
  controls();
  poll();
}

function showDetails(info) {
  if (info?.resources) monitor.snapshot(info.resources);
  if (permissions.viewLogs && info && "logs" in info) terminal.snapshot(info.logs);
}

async function poll() {
  timer = null;
  const ticket = generation;
  const engine = byId("engine");
  try {
    // Only request a Docker snapshot if the live stream failed.
    const snapshot = status[current?.id]?.state === "running" && !monitor.connected();
    const params = new URLSearchParams();
    if (!snapshot) params.set("resources","false");
    if (terminal.connected()) params.set("logs","false");
    const path = current ? "/" + current.id + (params.size ? "?" + params : "") : "";
    const states = await request("/servers/all-status" + path);
    if (ticket !== generation) return;
    status = states;
    if (Object.keys(states).length) {
      engine.textContent = "● Docker conectado";
      engine.dataset.ok = "true";
    } else {
      engine.textContent = "Nenhum servidor disponível.";
      delete engine.dataset.ok;
    }
    if (current) showDetails(status[current.id]);
  } catch (error) {
    if (ticket !== generation) return;
    if (error.status === 404 && current) {
      await populate().catch(report);
      return;
    }
    status = {};
    engine.dataset.ok = "false";
    engine.textContent = error.message;
    byId("metrics").textContent = "";
  } finally {
    if (ticket === generation) {
      controls();
      timer = setTimeout(() => { if (!document.hidden) poll(); }, current ? 5000 : 15000);
    }
  }
}

document.addEventListener("visibilitychange", () => {
  monitor.update(status[current?.id]?.state);
  if (current) terminal.update(status[current.id]?.state);
  if (!document.hidden && timer) {
    clearTimeout(timer);
    poll();
  }
});

async function populate(preferred) {
  const ticket = generation;
  const servers = await request("/servers");
  if (ticket !== generation) return;
  pages.load(servers, preferred);
}

async function dashboard() {
  const me = await request("/auth/me");
  form.reset();
  form.hidden = true;
  if (me.requiresTotp) {
    byId("title").textContent = "Proteja sua conta";
    byId("description").textContent = "Para administrar o painel, configure a verificação em duas etapas com um aplicativo autenticador.";
    byId("enrollment").hidden = false;
    byId("startEnrollment").focus();
    return;
  }
  byId("enrollment").hidden = true;
  admin = me.role === "ADMIN";
  status = {};
  accountPermissions = me.access.permissions;
  byId("new").hidden = !accountPermissions.accessAllServers;
  byId("openUsers").hidden = !accountPermissions.manageUsers;
  byId("openConfig").hidden = !admin;
  byId("start").parentElement.hidden = !admin;
  for (const id of ["openWorlds","openBackups","openTasks","openPlayers","worldsTab","playersTab","installNow"]) {
    byId(id).hidden = !admin;
  }
  document.querySelector("main").classList.add("open");
  byId("account").textContent = me.username;
  byId("panel").hidden = false;
  byId("panel").inert = true;
  byId("templatesLink").hidden = !accountPermissions.accessAllServers;
  byId("worldsLink").hidden = !admin;
  byId("loading").hidden = false;
  try {
    await populate();
  } finally {
    byId("loading").hidden = true;
    byId("panel").inert = false;
  }
}

const serverTypes = [...fields.serverType.options];
function filterTypes(select, bedrock) {
  const value = bedrock ? "VANILLA" : select.value;
  select.replaceChildren(...serverTypes.filter(o => !bedrock || o.value === "VANILLA").map(o => o.cloneNode(true)));
  select.value = value || "VANILLA";
}

function javaControls(form, type) {
  const fragment = byId("javaFields").content.cloneNode(true);
  const labels = [...fragment.querySelectorAll("label")];
  form.querySelector(".fields").append(fragment);
  const {javaVersion,loaderVersion,jvmFlags} = form.elements;
  function show(bedrock, pinned = false) {
    for (const label of labels) label.hidden = bedrock;
    const builds = {FABRIC:"0.19.5",FORGE:"54.1.22",NEOFORGE:"21.4.161"};
    const build = builds[type.value];
    loaderVersion.closest("label").hidden = bedrock || pinned || !build;
    loaderVersion.placeholder = build ? "Automática · ex. " + build : "Automática";
  }
  function load(bedrock, pinned, java) {
    javaVersion.value = java?.version || "";
    loaderVersion.value = java?.loaderVersion || "";
    jvmFlags.value = java?.jvmFlags || "";
    show(bedrock, pinned);
  }
  type.onchange = () => {
    loaderVersion.value = "";
    show(false);
  };
  function read() {
    if (javaVersion.closest("label").hidden) return undefined;
    return {version:Number(javaVersion.value) || null,
      loaderVersion:loaderVersion.closest("label").hidden ? "" : loaderVersion.value.trim(),
      jvmFlags:jvmFlags.value.trim().replace(/\s+/g," ")};
  }
  return {load,read,show};
}
const creationJava = javaControls(create,fields.serverType);

function configHelp() {
  const bed = fields.edition.value === "BEDROCK";
  fields.serverType.disabled = bed || fields.edition.disabled;
  fields.minecraftVersion.pattern = bed ? "LATEST|[0-9]{1,3}([.][0-9]{1,3}){2,3}" : "LATEST|[0-9]{1,3}([.][0-9]{1,3}){1,2}";
  creationJava.show(bed);
  fields.port.max = bed ? 65535 - Number(fields.maxPlayers.value) : 65535;
  byId("help").textContent = bed
    ? "Bedrock requer LATEST ou uma versão a partir de 1.26.50 e reserva uma porta UDP por jogador."
    : "Use LATEST ou uma versão como 1.21.4. O limite do contêiner inclui 1 GiB adicional para a JVM.";
}
fields.edition.onchange = () => {
  filterTypes(fields.serverType,fields.edition.value === "BEDROCK");
  fields.loaderVersion.value = "";
  fields.minecraftVersion.value = "LATEST";
  fields.port.value = fields.edition.value === "JAVA" ? 25565 : 19132;
  configHelp();
};
fields.maxPlayers.oninput = configHelp;
fields.serverName.oninput = () => {
  if (!fields.id.dataset.edited) fields.id.value = fields.serverName.value.normalize("NFD")
    .replace(/[\u0300-\u036f]/g,"").toLowerCase().replace(/[^a-z0-9]+/g,"-").slice(0,40).replace(/^-|-$/g,"");
};
fields.id.oninput = () => { fields.id.dataset.edited = "yes"; };
async function operate(action, data = {}) {
  if (busy || !current) return;
  const server = current;
  busy = true;
  cancelPoll();
  controls();
  const notice = byId("notice");
  notice.textContent = ({start:"Iniciando… O primeiro download pode levar alguns minutos.",stop:"Parando e salvando o mundo…",restart:"Reiniciando…",command:"Enviando…",archive:"Arquivando…"})[action];
  try {
    const result = await request("/servers/" + server.id + "/" + action, data);
    if (current !== server) return;
    if (action === "archive") {
      await populate();
    } else if (action === "command") {
      terminal.remember(data.command);
      byId("output").textContent = result.output || "Comando enviado. Confira o console.";
      byId("command").reset();
    } else status[server.id] = result;
    notice.textContent = "";
  } catch (error) { notice.textContent = error.message; }
  finally {
    busy = false;
    controls();
    if (current === server) poll();
  }
}
byId("eula").onchange = controls;
byId("start").onclick = () => operate("start",{acceptEula:byId("eula").checked});
byId("stop").onclick = () => {
  if (current && confirm("Parar " + current.serverName + "? Os jogadores conectados serão desconectados e o mundo será salvo.")) operate("stop");
};
byId("restart").onclick = () => operate("restart");
byId("archive").onclick = () => {
  if (confirm("Arquivar " + current.serverName + "? O contêiner parado será removido. A configuração e o mundo ficarão guardados no disco.")) {
    operate("archive",{confirm:current.id});
  }
};
byId("command").onsubmit = event => {
  event.preventDefault();
  operate("command",{command:byId("command").elements.line.value});
};

async function start() {
  const {requiresSetup} = await api("/auth/setup-status");
  if (requiresSetup) return showLogin(true);
  await dashboard();
}

form.addEventListener("submit", async event => {
  event.preventDefault();
  byId("submit").disabled = true;
  report(null);
  try {
    const endpoint = setup ? "/auth/setup-admin" : "/auth/login";
    await api(endpoint, Object.fromEntries(new FormData(form)));
    form.reset();
    await dashboard();
  } catch (error) {
    if (!setup && error.status === 401) {
      byId("loginCode").hidden = form.elements.code.disabled = true;
      form.elements.code.value = "";
    } else if (!setup && (error.status === 428 || !form.elements.code.disabled)) {
      byId("loginCode").hidden = form.elements.code.disabled = false;
      form.elements.code.value = "";
      form.elements.code.focus();
    }
    if (setup && error.status === 409) showLogin(false);
    report(error);
  } finally {
    byId("submit").disabled = false;
  }
});

async function logout() {
  report(null);
  try {
    await api("/auth/logout", {});
    history.replaceState(null, "", "/");
    showLogin(false);
  } catch (error) { report(error); }
}
byId("logout").onclick = byId("cancelEnrollment").onclick = logout;

window.addEventListener("DOMContentLoaded", () => start().catch(error => {
  if (error.status !== 401) report(error);
}));
