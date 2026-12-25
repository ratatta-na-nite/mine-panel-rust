"use strict";
{
  const dialog = byId("nodeDialog");
  const form = byId("nodeConfig");
  const code = byId("nodeCode");
  const state = byId("nodeState");
  const labels = {waiting:"Aguardando", stopped:"Parado", running:"Contêiner ativo", error:"Erro no agente"};
  let current;

  function action(id, fn) {
    const button = byId(id);
    button.onclick = async () => {
      button.disabled = true;
      byId("nodeError").textContent = "";
      try { await fn(); }
      catch (error) { byId("nodeError").textContent = error.message; }
      finally { button.disabled = false; }
    };
  }

  async function refresh() {
    const node = await request("/node");
    if (!dialog.open) return;
    current = node?.config;
    form.hidden = !node?.linked;
    byId("nodePair").hidden = !!node?.linked;
    byId("nodeRevoke").hidden = !node;
    if (!node?.linked) {
      state.textContent = node ? "Aguardando vínculo" : "Nenhum PC vinculado";
      return;
    }
    code.value = "";
    code.hidden = true;
    state.textContent = (node.online ? labels[node.status] : "Sem conexão") +
      (current.running ? " · Início solicitado" : " · Parada solicitada");
    for (const name of ["version","memory","players"]) form.elements[name].value = current[name];
  }

  action("openNode", async () => {
    state.textContent = "Consultando…";
    byId("nodeOrigin").textContent = location.origin;
    byId("nodePair").hidden = form.hidden = byId("nodeRevoke").hidden = true;
    dialog.showModal();
    await refresh();
  });
  dialog.onclose = () => { code.value = ""; code.hidden = true; };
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
  action("nodeRevoke", async () => {
    if (!confirm("Revogar acesso? O contêiner continuará no PC. Pare o servidor antes de desvincular.")) return;
    await request("/node",{}, "DELETE");
    dialog.close();
  });
  action("nodeStop", async () => {
    if (!confirm("Parar o servidor e desconectar os jogadores?")) return;
    await request("/node",{running:false});
    await refresh();
  });
  form.onsubmit = async event => {
    event.preventDefault();
    byId("nodeError").textContent = "";
    try {
      const {version,memory,players} = form.elements;
      await request("/node",{expected:current,config:{running:true,version:version.value.trim(),memory:memory.valueAsNumber,players:players.valueAsNumber}});
      await refresh();
    } catch (error) { byId("nodeError").textContent = error.message; }
  };
}
