"use strict";

const pages = (() => {
  const links = [...byId("pages").querySelectorAll("a")];
  const tabs = [...byId("serverTabs").querySelectorAll("a")];
  const search = byId("searchDialog");
  const filter = byId("filterServers");
  const list = byId("servers");
  let servers = [], page = "", route = "";

  function reset() {
    page = route = "";
    servers = [];
    search.close();
    for (const id of ["workspace","directory","preferences","templates"]) byId(id).hidden = true;
    byId("pageTitle").textContent = "";
    input.value = "";
    list.replaceChildren();
    filter.value = "";
    byId("results").replaceChildren();
    templates.reset();
  }

  function updateCards() {
    if (byId("directory").hidden) return;
    const running = servers.filter(s => status[s.id]?.state === "running").length;
    byId("summary").textContent = page === "worlds" ? "Escolha o servidor para gerenciar seus mundos."
      : servers.length + " cadastrados · " + running + " em execução";
    for (const button of list.querySelectorAll("button")) {
      const info = status[button.value];
      button.querySelector("span").textContent = describe(info);
      button.classList.toggle("online", info?.state === "running");
    }
  }

  function showCards() {
    const term = filter.value.trim().toLowerCase();
    const visible = servers.filter(s => (s.serverName + " " + s.id).toLowerCase().includes(term));
    list.replaceChildren(...visible.map(server => {
      const row = document.createElement("li");
      const button = element("button", "");
      button.value = server.id;
      button.append(element("small", server.edition === "JAVA" ? server.serverType : "BEDROCK"),
        element("strong", server.serverName), element("span", ""),
        element("div", server.minecraftVersion + " · " + server.memoryMb + " MiB · :" + server.port, "hint"));
      button.onclick = () => {
        const worlds = page === "worlds";
        go("servers/" + server.id + (worlds ? "/manage" : ""));
        if (worlds && current === server) byId("openWorlds").click();
      };
      row.append(button);
      return row;
    }));
    byId("empty").textContent = visible.length ? "" : servers.length ? "Nenhum resultado."
      : accountPermissions.accessAllServers ? "Crie seu primeiro servidor ou escolha um modelo."
      : "Sua conta ainda não tem acesso a servidores.";
    updateCards();
  }
  filter.oninput = showCards;

  function updateTabs() {
    byId("manageTab").hidden = !(admin || permissions.viewServerFiles || permissions.changeServerVersion);
    byId("consoleTab").hidden = !(permissions.viewLogs || permissions.useConsole);
    byId("consoleHint").hidden = !byId("console").hidden;
    const requested = route.split("/")[2];
    const active = tabs.find(t => !t.hidden && t.dataset.tab === requested) || tabs[0];
    for (const tab of tabs) {
      tab.href = "#/servers/" + current.id + "/" + tab.dataset.tab;
      tab.setAttribute("aria-current", tab === active ? "page" : "false");
    }
    byId("overviewPane").hidden = active.dataset.tab !== "overview";
    byId("storage").hidden = active.dataset.tab !== "manage";
    byId("consolePane").hidden = active.dataset.tab !== "console";
  }

  function render() {
    if (byId("panel").hidden) return;
    const [name, id] = route.split("/");
    const server = name === "servers" && servers.find(s => s.id === id);
    const active = links.find(a => !a.hidden && a.hash === "#/" + name) || links[0];
    page = active.hash.slice(2);
    for (const link of links) link.setAttribute("aria-current", link === active ? "page" : "false");
    create.hidden = true;
    byId("pageTitle").textContent = active.textContent;
    byId("preferences").hidden = page !== "settings";
    byId("templates").hidden = page !== "templates";
    byId("workspace").hidden = !server;
    byId("directory").hidden = !!server || !["home","servers","worlds"].includes(page);
    filter.hidden = page === "home";
    filter.value = "";
    if (server) {
      if (current !== server) select(server);
      else updateTabs();
    } else {
      if (current) closeServer();
      if (!byId("directory").hidden) showCards();
      if (page === "templates") templates.show(servers);
      if (!timer) {
        cancelPoll();
        poll();
      }
    }
    byId("pageTitle").focus({preventScroll:true});
    window.scrollTo(0,0);
  }

  function go(path, replace = false) {
    if (byId("panel").hidden || byId("panel").inert) return;
    if (busy || templates.saving() || document.querySelector("dialog[open]")) {
      history.replaceState(null, "", "#/" + route);
      return;
    }
    route = path;
    const hash = "#/" + path;
    if (location.hash !== hash) history[replace ? "replaceState" : "pushState"](null, "", hash);
    render();
  }
  window.addEventListener("hashchange", () => go(location.hash.slice(2)));

  function load(items, preferred) {
    servers = items;
    const path = preferred ? "servers/" + preferred : location.hash.slice(2) || "home";
    route = path.startsWith("servers/") && !servers.some(s => s.id === path.split("/")[1]) ? "servers" : path;
    if (location.hash !== "#/" + route) history.replaceState(null, "", "#/" + route);
    render();
  }

  const input = byId("searchInput");
  function results() {
    const term = input.value.trim().toLowerCase();
    const matches = [];
    function add(label, action) {
      if (!label.toLowerCase().includes(term)) return;
      const button = element("button", label, "secondary");
      button.onclick = () => { search.close(); action(); };
      matches.push(button);
    }
    for (const a of [...links, ...(current ? tabs : [])]) {
      if (!a.hidden) add(a.textContent, () => go(a.hash.slice(2)));
    }
    const actions = [byId("new"), byId("openSecurity"), byId("openUsers")];
    if (current) actions.push(byId("openConfig"), ...byId("storage").querySelectorAll("button"));
    for (const button of actions) {
      if (!button.hidden && !button.disabled) add(button.textContent, () => button.click());
    }
    for (const s of servers) add(s.serverName + " · " + s.id, () => go("servers/" + s.id));
    byId("results").replaceChildren(...(matches.length ? matches : ["Nenhum resultado."]));
  }
  byId("searchButton").onclick = () => {
    input.value = "";
    results();
    search.showModal();
    input.focus();
  };
  byId("closeSearch").onclick = () => search.close();
  input.oninput = results;
  input.onkeydown = event => {
    if (event.key === "Enter") byId("results").querySelector("button")?.click();
  };
  document.addEventListener("keydown", event => {
    if (byId("panel").hidden || event.target.closest("input,textarea,select,[contenteditable]") ||
        document.querySelector("dialog[open]") || event.altKey || event.repeat) return;
    if ((event.ctrlKey || event.metaKey) ? event.key.toLowerCase() === "k" : event.key === "/") {
      event.preventDefault();
      byId("searchButton").click();
    }
  });
  return {load, reset, updateCards, updateTabs};
})();
