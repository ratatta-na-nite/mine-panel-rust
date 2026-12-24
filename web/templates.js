"use strict";

const templates = (() => {
  const edition = byId("editionFilter");
  const category = byId("categoryFilter");
  const cards = byId("models");
  const error = byId("catalogError");
  let catalog, servers, selected, saving = false, revision = 0;

  function reset() {
    revision++;
    catalog = servers = selected = null;
    cards.replaceChildren();
    error.textContent = "";
    category.options.length = 1;
    edition.value = "";
    create.reset();
  }

  function open(model, values) {
    if (saving) return;
    selected = model;
    create.reset();
    delete fields.id.dataset.edited;
    filterTypes(fields.serverType,values?.edition === "BEDROCK");
    if (values) {
      for (const [key, value] of Object.entries(values)) if (key !== "java") fields[key].value = value;
    }
    creationJava.load(fields.edition.value === "BEDROCK",false,values?.java);
    fields.edition.disabled = !!model;
    configHelp();
    byId("createError").hidden = true;
    create.querySelector("h2").textContent = model ? "Personalizar · " + model.defaults.serverName : "Novo servidor";
    create.hidden = false;
    fields.serverName.focus();
  }

  async function save(model, data, message) {
    if (saving) return;
    saving = true;
    cards.inert = create.inert = true;
    message.hidden = true;
    try {
      let url = "/servers";
      if (model) {
        url = "/server-templates/" + model.defaults.id;
        delete data.edition;
        delete data.serverType;
      }
      await request(url, data);
      create.hidden = true;
      await populate(data.id);
    } catch (e) {
      message.textContent = e.message;
      message.hidden = false;
      if (create.hidden && message !== error) report(e);
    } finally {
      saving = cards.inert = create.inert = false;
    }
  }

  function suggest(base) {
    const values = {...base};
    for (let i = 2; servers.some(s => s.id === values.id); i++) {
      values.id = base.id + "-" + i;
      values.serverName = base.serverName + " " + i;
    }
    const extra = base.edition === "BEDROCK" ? base.maxPlayers : 0;
    let port = Number(base.port);
    const sorted = [...servers].sort((a,b) => Number(a.port) - Number(b.port));
    for (const s of sorted) {
      if (Number(s.port) > port + extra) break;
      const last = Number(s.port) + (s.edition === "BEDROCK" ? s.maxPlayers : 0);
      port = Math.max(port, last + 1);
    }
    values.port = String(port);
    return values;
  }

  function card(model) {
    const values = suggest(model.defaults);
    const article = document.createElement("article");
    const quick = element("button", "Criar agora");
    const customize = element("button", "Personalizar", "secondary");
    quick.onclick = () => save(model, {...values}, error);
    customize.onclick = () => open(model, values);
    const actions = element("div", "", "row");
    actions.append(quick, customize);
    const mode = model.game.gameMode === "creative" ? "Criativo · Pacífico" : "Sobrevivência · Normal";
    const label = values.edition === "JAVA" ? "Java · " + values.serverType : "Bedrock";
    article.append(element("small", label + " / " + model.category), element("h3", values.serverName),
      element("p", values.memoryMb + " MiB · " + values.maxPlayers + " jogadores · :" + values.port),
      element("p", mode +
        (model.game.useAikarFlags ? " · Aikar" : ""), "hint"), actions);
    return article;
  }

  function render() {
    if (!catalog) return;
    const items = catalog.filter(m => (!edition.value || m.defaults.edition === edition.value)
      && (!category.value || m.category === category.value));
    cards.replaceChildren(...items.map(card));
    if (!items.length) cards.textContent = "Nenhum modelo para essa combinação.";
  }

  async function show(items) {
    servers = items;
    error.textContent = "";
    error.hidden = false;
    if (catalog) return render();
    const ticket = ++revision;
    cards.textContent = "Carregando modelos…";
    try {
      const models = await request("/server-templates");
      if (ticket !== revision) return;
      catalog = models;
      for (const name of new Set(models.map(m => m.category))) category.add(new Option(name, name));
      render();
    } catch (e) {
      if (ticket !== revision) return;
      const retry = element("button", "Tentar novamente");
      retry.onclick = () => show(servers);
      cards.replaceChildren(retry);
      error.textContent = e.message;
    }
  }

  edition.onchange = category.onchange = render;
  byId("new").onclick = () => open(null);
  byId("cancel").onclick = () => { create.hidden = true; };
  create.onsubmit = event => {
    event.preventDefault();
    const data = Object.fromEntries(new FormData(create));
    for (const key of ["javaVersion","loaderVersion","jvmFlags"]) delete data[key];
    data.java = creationJava.read();
    data.serverType = fields.serverType.value;
    data.memoryMb = Number(data.memoryMb);
    data.maxPlayers = Number(data.maxPlayers);
    save(selected, data, byId("createError"));
  };
  return {show, reset, saving: () => saving};
})();
