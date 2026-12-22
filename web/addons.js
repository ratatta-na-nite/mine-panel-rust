"use strict";

function addonManager(run, call, update) {
  const search = byId("addonSearch");
  const list = byId("addonList");
  const input = byId("addonInput");
  const titles = {behavior:"Comportamentos",resource:"Recursos"};
  let data;

  function row(pack, count) {
    const {kind,id,name,enabled,position} = pack;
    const detail = enabled ? "Ativo · posição " + position : "Inativo";
    const box = entryRow(name,"v" + pack.version + " · " + detail);
    box.firstChild.append(element("span",id,"hint"));
    function action(label, change, css = "secondary") {
      const button = element("button",label,css);
      button.dataset.stopped = "";
      button.setAttribute("aria-label",label + " · " + name);
      button.onclick = () => {
        if (change === "archive" && !confirm("Arquivar " + name + " fora da pasta do jogo?")) return;
        run(async () => {
          render(await call("/addons",{action:change,kind,id,world:data.world}));
          return "Complementos atualizados.";
        },"Salvando…");
      };
      box.append(button);
    }
    if (data.ready) {
      if (position > 1) action("↑ Subir","up");
      if (enabled && position < count) action("↓ Descer","down");
      action(enabled ? "Desativar" : "Ativar",enabled ? "disable" : "enable");
    }
    if (!enabled) action("Arquivar","archive","danger");
    return box;
  }

  function filter() {
    if (!data) return;
    const term = search.value.trim().toLowerCase();
    list.replaceChildren();
    for (const [kind,title] of Object.entries(titles)) {
      const group = data.packs.filter(p => p.kind === kind);
      const count = group.filter(p => p.enabled).length;
      const visible = group.filter(p => p.name.toLowerCase().includes(term) || p.id.includes(term));
      if (!visible.length) continue;
      visible.sort((a,b) => (a.position ?? Infinity) - (b.position ?? Infinity) || a.name.localeCompare(b.name));
      list.append(element("h3",title + " · " + count + " ativos"),...visible.map(p => row(p,count)));
    }
    if (!list.childElementCount) list.textContent = term ? "Nenhum resultado." : "Nenhum complemento instalado.";
    update();
  }

  function render(result) {
    data = result;
    byId("addonWorld").textContent = "Mundo · " + result.world;
    const warnings = [...result.warnings];
    if (!result.ready) warnings.unshift("Gere ou importe o mundo para ativar os pacotes.");
    byId("addonWarnings").textContent = warnings.join("\n");
    filter();
  }

  function reset() {
    data = null;
    search.value = input.value = "";
    list.replaceChildren();
    byId("addonWorld").textContent = byId("addonWarnings").textContent = "";
  }

  async function load() {
    reset();
    render(await call("/addons"));
  }

  search.oninput = filter;
  byId("reloadAddons").onclick = () => run(load);
  byId("importAddon").onclick = () => input.click();
  input.onchange = () => {
    const file = input.files[0];
    input.value = "";
    if (!file) return;
    run(async () => {
      if (file.size > 64 * 1048576) throw new Error("O limite é 64 MiB.");
      const result = await transfers.send([{kind:"addon",name:file.name,file}]);
      search.value = "";
      render(result ?? await call("/addons"));
      return "Importação concluída. Confira a ativação no mundo selecionado.";
    },"Verificando complementos…");
  };
  return {load,reset};
}
