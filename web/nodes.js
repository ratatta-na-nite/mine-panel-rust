"use strict";
{
  const dialog = byId("nodeDialog");
  const form = byId("nodeConfig");
  const limits = byId("nodeLimits");
  const grant = byId("nodeGrant");
  const select = byId("nodeSelect");
  const code = byId("nodeCode");
  const state = byId("nodeState");
  const labels = {waiting:"Aguardando", stopped:"Parado", running:"Contêiner ativo", error:"Erro no agente"};
  const resources = ["cpus","memory","players"];
  let current, selected, generation = 0;

  function run(fn) {
    return async event => {
      event?.preventDefault();
      const button = event?.submitter || event?.currentTarget;
      if (button) button.disabled = true;
      byId("nodeError").textContent = "";
      try { await fn(); }
      catch (error) { byId("nodeError").textContent = error.message; }
      finally { if (button) button.disabled = false; }
    };
  }

  function action(id, fn) {
    byId(id).onclick = run(fn);
  }

  function button(text, fn) {
    const item = element("button", text, "secondary");
    item.onclick = run(fn);
    return item;
  }

  async function remove(entry) {
    if (!confirm("Remover vínculo ou convite de " + entry.username + "?")) return;
    await request("/node/access",{id:entry.id},"DELETE");
    await refresh();
  }

  function renderAccess(entries) {
    const inbox = byId("nodeInbox");
    const members = byId("nodeMembers");
    inbox.replaceChildren();
    members.replaceChildren();
    select.replaceChildren(new Option("Meu PC", ""));
    for (const entry of entries) {
      if (!entry.mine && !entry.expires) {
        select.add(new Option("PC de " + entry.username, entry.owner));
        continue;
      }
      const rights = ["Visualizar"];
      if (entry.operate) rights.push("iniciar e parar");
      if (entry.tune) rights.push("ajustar recursos");
      const expiry = entry.expires ? " · Expira em " + new Date(entry.expires*1000).toLocaleString() : "";
      const row = entryRow((entry.mine ? "" : "Convite de ") + entry.username, rights.join(", ") + expiry);
      if (entry.mine) {
        row.append(button("Editar", () => {
          grant.elements.username.value = entry.username;
          grant.elements.operate.checked = entry.operate;
          grant.elements.tune.checked = entry.tune;
          grant.elements.username.focus();
        }),button("Remover", () => remove(entry)));
        members.append(row);
      } else {
        row.append(button("Aceitar", async () => {
          await request("/node/accept",{id:entry.id});
          await refresh(String(entry.owner));
        }),button("Recusar", () => remove(entry)));
        inbox.append(row);
      }
    }
  }

  const describeCaps = c => c.cpus + " CPU · " + c.memory + " MiB · " + c.players + " jogadores";
  const path = () => selected ? "/node?owner=" + selected.owner : "/node";

  async function refresh(owner = select.value) {
    const ticket = ++generation;
    state.textContent = "Consultando…";
    form.hidden = byId("nodeOwner").hidden = byId("nodeLeave").hidden = true;
    byId("nodePair").hidden = byId("nodeRevoke").hidden = true;
    const entries = await request("/node/access");
    if (!dialog.open || ticket !== generation) return;
    renderAccess(entries);
    selected = entries.find(e => !e.mine && !e.expires && String(e.owner) === owner);
    select.value = selected ? owner : "";
    const node = await request(path());
    if (!dialog.open || ticket !== generation) return;
    byId("nodePair").hidden = !!node?.linked || !!selected;
    byId("nodeRevoke").hidden = !node || !!selected;
    if (!node?.linked) {
      state.textContent = node ? "Aguardando vínculo" : "Nenhum PC vinculado";
      return;
    }
    code.value = "";
    code.hidden = true;
    current = node.config;
    form.hidden = false;
    byId("nodeLeave").hidden = !selected;
    byId("nodeOwner").hidden = !!selected;
    state.textContent = (node.online ? labels[node.status] : "Sem conexão") +
      (current.running ? " · Início solicitado" : " · Parada solicitada");
    form.elements.version.value = current.version;
    form.elements.version.disabled = !!selected;
    const caps = {};
    for (const name of resources) {
      const local = node.local?.[name] ?? node.limits[name];
      caps[name] = Math.min(node.limits[name],local);
      form.elements[name].value = current[name];
      form.elements[name].max = caps[name];
      form.elements[name].disabled = !node.tune;
      limits.elements[name].value = caps[name];
      limits.elements[name].max = local;
    }
    byId("nodeCaps").textContent = "Limites disponíveis · " + describeCaps(caps);
    byId("nodeLocal").textContent = node.local ? "Máximo local · " + describeCaps(node.local) : "Atualize o agente para definir limites e convidar membros.";
    limits.hidden = grant.hidden = !node.local;
    byId("nodeSave").hidden = !node.tune;
    byId("nodeStart").hidden = !node.operate || current.running;
    byId("nodeStop").hidden = !node.operate || !current.running;
  }

  action("openNode", async () => {
    byId("nodeOrigin").textContent = location.origin;
    byId("nodeInbox").replaceChildren();
    select.replaceChildren(new Option("Meu PC", ""));
    dialog.showModal();
    await refresh();
  });
  dialog.onclose = () => {
    generation++;
    code.value = "";
    code.hidden = true;
    grant.reset();
  };
  select.onchange = run(refresh);
  action("nodeClose", () => dialog.close());
  action("nodeInvite", async () => {
    const invite = await request("/node/invite",{});
    if (!dialog.open) return;
    code.hidden = false;
    code.value = invite.code;
    code.select();
    await refresh();
  });
  action("nodeRefresh", refresh);
  action("nodeLeave", () => remove(selected));
  action("nodeRevoke", async () => {
    if (!confirm("Revogar todos os acessos? O contêiner continuará no PC. Pare o servidor antes de desvincular.")) return;
    await request("/node",{}, "DELETE");
    dialog.close();
  });

  function values(fields) {
    return Object.fromEntries(resources.map(name => [name,fields[name].valueAsNumber]));
  }

  async function save(data) {
    await request(path(),data);
    await refresh();
  }

  action("nodeStart", () => save({running:true}));
  action("nodeStop", () => {
    if (confirm("Parar o servidor e desconectar os jogadores?")) return save({running:false});
  });
  form.onsubmit = run(() => save({expected:current, config:{...current,...values(form.elements),version:form.elements.version.value.trim()}}));
  limits.onsubmit = run(async () => {
    await request("/node/limits",values(limits.elements));
    await refresh();
  });
  grant.onsubmit = run(async () => {
    const {username,operate,tune} = grant.elements;
    await request("/node/access",{username:username.value.trim(),operate:operate.checked,tune:tune.checked});
    grant.reset();
    await refresh();
  });
}
