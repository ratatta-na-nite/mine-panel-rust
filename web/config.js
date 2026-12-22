"use strict";

const serverConfig = (() => {
  const dialog = byId("config");
  const form = byId("configForm");
  const fields = form.elements;
  const tabs = byId("configNav").querySelectorAll("button");
  const inputs = [...form.querySelectorAll("input,select")];
  const switches = ["useAikarFlags", "pvp", "allowFlight", "commandBlock", "allowCheats", "texturepackRequired"];
  const basic = ["serverName", "port", "maxPlayers", "memoryMb"];
  const save = byId("configSave");
  const reset = byId("configReset");
  const error = byId("configError");
  let server, initial, saving;

  for (const name of switches) {
    fields[name].add(new Option("Manter no servidor", ""));
    fields[name].add(new Option("Sim", "true"));
    fields[name].add(new Option("Não", "false"));
  }

  function section(id) {
    for (const tab of tabs) {
      const target = tab.getAttribute("aria-controls");
      tab.setAttribute("aria-pressed", target === id);
      byId(target).hidden = target !== id;
    }
  }
  for (const tab of tabs) tab.onclick = () => section(tab.getAttribute("aria-controls"));

  function changes() {
    return inputs.filter(input => input.value !== initial[input.name]);
  }

  function update(state) {
    if (!dialog.open) return;
    const bedrock = server.edition === "BEDROCK";
    const locked = !isStopped(state);
    const count = Number(fields.maxPlayers.value);
    const port = Number(fields.port.value);
    fields.port.disabled = locked || !server.localOnly;
    fields.maxPlayers.disabled = bedrock && locked;
    fields.port.max = bedrock ? 65535 - count : 65535;
    byId("configPorts").textContent = bedrock
      ? "TCP " + port + " · UDP " + (port + 1) + "–" + (port + count)
      : "TCP " + port;
    byId("configMemory").textContent = bedrock ? "Limite do contêiner."
      : "Limite com a JVM: " + (Number(fields.memoryMb.value) + 1024) + " MiB.";
    const network = !server.localOnly ? "A porta publicada é definida em JAVA_BINDINGS."
      : !state ? "Conecte o Docker para verificar as portas do servidor parado."
      : locked ? "Pare o servidor para alterar a porta."
      : "O painel verifica conflitos com as portas reservadas pelos outros servidores.";
    byId("configNetwork").textContent = network;
    fields.maxPlayers.title = fields.maxPlayers.disabled ? "A faixa UDP depende do número de jogadores." : "";
    const dirty = changes();
    const blocked = dirty.some(input => input.disabled);
    save.disabled = saving || !dirty.length || blocked;
    reset.disabled = saving || !dirty.length;
    byId("configChanges").textContent = blocked ? "A rede ficou bloqueada. Pare o servidor ou desfaça as alterações."
      : dirty.length ? "Alterações pendentes: " + dirty.map(input => input.labels[0].firstChild.textContent.trim()).join(", ")
      : bedrock && locked ? "O limite de jogadores também exige o servidor parado e o Docker conectado."
      : "Nenhuma alteração pendente";
  }

  function restore() {
    for (const input of inputs) input.value = initial[input.name];
    error.textContent = "";
    update(status[server.id]?.state);
  }

  byId("openConfig").onclick = () => {
    if (!admin || !current || saving) return;
    server = current;
    const bedrock = server.edition === "BEDROCK";
    byId("configContext").textContent = server.serverName + " · " + server.id + " · "
      + (bedrock ? "Bedrock" : "Java · " + server.serverType) + " " + server.minecraftVersion;
    for (const label of form.querySelectorAll("[data-edition]")) {
      label.hidden = label.querySelector("input,select").disabled = label.dataset.edition !== server.edition;
    }
    const spectator = fields.gameMode.querySelector('[value="spectator"]');
    spectator.hidden = spectator.disabled = bedrock;
    fields.viewDistance.min = bedrock ? 5 : 2;
    initial = Object.fromEntries(inputs.map(({name}) => [
      name, String(basic.includes(name) ? server[name] : server.game?.[name] ?? "")
    ]));
    section("configGeneral");
    dialog.showModal();
    restore();
    fields.serverName.focus();
  };
  function close() {
    if (!saving && (!changes().length || confirm("Descartar as alterações deste servidor?"))) dialog.close();
  }
  dialog.oncancel = event => { event.preventDefault(); close(); };
  byId("closeConfig").onclick = close;
  reset.onclick = restore;
  form.oninput = () => {
    error.textContent = "";
    update(status[server.id]?.state);
  };

  function payload() {
    const game = {};
    for (const input of inputs) {
      const {name, value} = input;
      if (input.disabled || !value || basic.includes(name)) continue;
      game[name] = switches.includes(name) ? value === "true" : input.type === "number" ? Number(value) : value;
    }
    return {
      configRevision: server.configRevision, game,
      serverName: fields.serverName.value.trim(), port: String(fields.port.valueAsNumber),
      maxPlayers: Number(fields.maxPlayers.value), memoryMb: Number(fields.memoryMb.value)
    };
  }

  form.onsubmit = async event => {
    event.preventDefault();
    if (save.disabled || server !== current) return;
    for (const field of [fields.serverName, fields.motd]) {
      const text = field.value;
      field.setCustomValidity(text && (!text.trim() || /[$%]/.test(text))
        ? "Use um texto sem os caracteres $ e %." : "");
    }
    const invalid = inputs.find(input => input.willValidate && !input.validity.valid);
    if (invalid) {
      section(invalid.closest("section").id);
      invalid.reportValidity();
      return;
    }
    const id = server.id;
    const data = payload();
    saving = form.inert = true;
    save.textContent = "Salvando…";
    try {
      await request("/servers/" + id, data, "PUT");
      if (server !== current) return;
      dialog.close();
      await populate(id);
      if (current?.id === id) byId("notice").textContent = "Configuração salva. As alterações serão aplicadas no próximo início.";
    } catch (err) {
      if (dialog.open) error.textContent = err.message;
      else if (err.status !== 401) report(err);
    } finally {
      saving = form.inert = false;
      save.textContent = "Salvar alterações";
      update(status[id]?.state);
    }
  };
  return {update};
})();
