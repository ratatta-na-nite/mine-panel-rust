"use strict";

const storage = (() => {
  const dialog = byId("manager");
  const entries = byId("entries");
  const editor = byId("editor");
  const text = editor.querySelector("textarea");
  const message = byId("storageMessage");
  const names = new Intl.Collator("pt-BR", {numeric:true});
  const sizes = new Intl.NumberFormat("pt-BR", {maximumFractionDigits:1});
  let session, pending, worlds, dir, file, locked;

  function close() {
    session = null;
    hideMenu();
    items = [];
    selected.clear();
    dialog.close();
    entries.replaceChildren();
    file = null;
    text.value = "";
  }

  function inLibrary(path) {
    return ["FORGE","NEOFORGE"].includes(current?.serverType) && path?.split("/")[0].toLowerCase() === "libraries";
  }

  function update(state = status[current?.id]?.state) {
    if (!dialog.open) return;
    const stopped = isStopped(state);
    const protectedPath = !permissions.useServerFiles || locked || file?.protected;
    byId("lockHint").textContent = !permissions.useServerFiles ? "Sua conta tem acesso somente para leitura." : locked && inLibrary(dir)
      ? "Somente leitura. Você está vendo a pasta local. O servidor usa as bibliotecas do volume Linux do Docker."
      : protectedPath ? "Somente leitura. Use a aba Mundos para gerenciar os mapas." : stopped
      ? worlds ? "Arquivar preserva os arquivos fora da pasta do jogo." : "Edição em UTF-8 até 1 MiB. Envio de ZIP até 1 GiB e demais arquivos até 64 MiB."
      : "Somente leitura. Pare o servidor e verifique a conexão com o Docker para fazer alterações ou exportar mundos.";
    for (const button of dialog.querySelectorAll("button")) {
      button.disabled = pending || (button.hasAttribute("data-write") && (!stopped || protectedPath));
    }
    if (!worlds && editor.hidden) selection(pending || !stopped || protectedPath);
    text.readOnly = !stopped || pending || !!protectedPath;
  }

  function discard() {
    return editor.hidden || text.value === file.original || confirm("Descartar as alterações não salvas?");
  }

  function requestData(path, data) {
    const active = session;
    return request(active.base + path, data).then(value => {
      if (active !== session) throw new Error("O servidor selecionado mudou.");
      return value;
    });
  }

  async function run(task, progress = "Carregando…") {
    if (pending || !session) return;
    const active = session;
    hideMenu();
    pending = true;
    message.textContent = progress;
    update();
    try {
      await task();
      if (active === session) message.textContent = "";
    } catch (error) {
      if (active === session) message.textContent = error.message;
    } finally {
      if (active === session) { pending = false; update(); }
    }
  }

  function button(label, action, write = false, css = "secondary") {
    const el = element("button",label,css);
    if (write) el.dataset.write = "";
    el.onclick = action;
    return el;
  }

  function download(url, name) {
    run(async () => {
      downloadBlob(await requestData(url), name);
    }, "Preparando download…");
  }

  const join = name => dir ? dir + "/" + name : name;
  const content = path => "/files/content?path=" + encodeURIComponent(path);
  const pack = name => "/worlds/zip?name=" + encodeURIComponent(name);

  function edit(path, data = {}, readOnly = false) {
    file = {path, protected:readOnly, revision:data.revision, crlf:data.text?.includes("\r\n")};
    byId("editing").textContent = path;
    text.value = data.text || "";
    file.original = text.value;
    byId("browser").hidden = true;
    editor.hidden = false;
    update();
    text.focus();
  }

  function change(data) {
    run(async () => {
      await requestData(worlds ? "/worlds" : "/files", data);
      await list(worlds,dir);
    }, "Salvando…");
  }

  function readable(bytes) {
    if (bytes < 1024) return bytes + " B";
    return bytes < 1048576 ? sizes.format(bytes / 1024) + " KiB" : sizes.format(bytes / 1048576) + " MiB";
  }

  function breadcrumbs() {
    const path = byId("storagePath");
    path.replaceChildren(button("mc-data",() => browse(false)));
    const parts = dir ? dir.split("/") : [];
    parts.forEach((name,i) => {
      const target = parts.slice(0,i + 1).join("/");
      path.append(" / ",button(name,() => browse(false,target)));
    });
  }

  const selected = new Map();
  const selectAll = byId("selectAll");
  const menu = byId("fileMenu");
  const isZip = item => !item.directory && /\.zip$/i.test(item.name);
  let items = [];

  function selection(disabled) {
    const count = selected.size;
    const files = [...selected.values()];
    const boxes = entries.querySelectorAll("input");
    selectAll.disabled = disabled || !boxes.length || boxes.length > 100;
    selectAll.checked = count > 0 && count === boxes.length;
    selectAll.indeterminate = count > 0 && count < boxes.length;
    for (const box of boxes) box.disabled = disabled || (count >= 100 && !box.checked);
    for (const control of dialog.querySelectorAll("[data-batch]")) {
      control.disabled = disabled || !count || (control.dataset.batch === "extract" && !files.every(isZip));
    }
    const bytes = files.reduce((sum,item) => sum + (item.directory ? 0 : item.size),0);
    byId("fileStatus").textContent = items.length + " itens · " + count + " selecionados" +
      (count ? " · " + readable(bytes) + " em arquivos avulsos" : "") + (boxes.length > 100 ? " · máximo de 100 por lote" : "");
  }

  function mark(box) {
    if (box.checked) selected.set(box.value,items[box.dataset.index]);
    else selected.delete(box.value);
    box.parentElement.toggleAttribute("data-selected",box.checked);
  }

  selectAll.onchange = () => {
    for (const box of entries.querySelectorAll("input")) {
      box.checked = selectAll.checked;
      mark(box);
    }
    update();
  };

  function batch(action, paths) {
    const compress = action === "compress";
    const label = compress ? "Caminho do novo ZIP a partir de mc-data" :
      "Pasta de destino existente a partir de mc-data. Deixe em branco para usar a raiz." +
      (action === "extract" ? " Cada ZIP será extraído em uma nova pasta com o nome do arquivo." : "");
    const destination = prompt(label,compress ? join("arquivos.zip") : dir);
    if (destination === null) return;
    run(async () => {
      await requestData("/files/batch",{action,paths,destination});
      await list(false,dir);
    },"Processando " + paths.length + " itens…");
  }
  for (const control of dialog.querySelectorAll("[data-batch]")) {
    control.onclick = () => batch(control.dataset.batch,[...selected.keys()]);
  }

  function hideMenu() {
    menu.hidden = true;
    menu.replaceChildren();
  }

  dialog.addEventListener("pointerdown",event => { if (!menu.contains(event.target)) hideMenu(); });
  dialog.addEventListener("focusin",event => { if (!menu.contains(event.target)) hideMenu(); });
  entries.onscroll = hideMenu;

  function showMenu(event, item, open) {
    event.preventDefault();
    if (pending) return;
    const {name,directory} = item;
    const path = join(name);
    const add = (label,action,write,css) => menu.append(button(label,() => {hideMenu(); action();},write,css));
    hideMenu();
    if (open) add("Abrir",open);
    if (!directory) add("Baixar",() => download(content(path),name));
    if (!item.protected && permissions.useServerFiles) {
      add("Renomear",() => {
        const next = prompt("Novo nome",name);
        if (next && next !== name) change({action:"rename",path,name:next});
      },true);
      for (const control of dialog.querySelectorAll("[data-batch]")) {
        const action = control.dataset.batch;
        if (action !== "extract" || isZip(item)) add(control.textContent,() => batch(action,[path]),true);
      }
      add("Arquivar",() => {
        if (confirm("Mover " + path + " para fora da pasta do jogo? Os dados ficarão no disco.")) {
          change({action:"trash",path,confirm:path});
        }
      },true,"danger");
    }
    const bounds = dialog.getBoundingClientRect();
    const anchor = event.currentTarget.getBoundingClientRect();
    const x = event.clientX || anchor.left;
    const y = event.clientY || anchor.bottom;
    menu.hidden = false;
    menu.style.left = Math.max(0,Math.min(x - bounds.left,dialog.clientWidth - menu.offsetWidth - 8)) + "px";
    menu.style.top = dialog.scrollTop + Math.max(0,Math.min(y - bounds.top,dialog.clientHeight - menu.offsetHeight - 8)) + "px";
    update();
    menu.querySelector("button:enabled")?.focus({preventScroll:true});
  }

  function fileRow(item,index) {
    const {name,directory,size} = item;
    const path = join(name);
    const row = element("div","","row entry");
    if (!item.protected && permissions.useServerFiles) {
      const box = document.createElement("input");
      box.type = "checkbox";
      box.value = path;
      box.dataset.index = index;
      box.setAttribute("aria-label","Selecionar " + name);
      box.onchange = () => {mark(box); update();};
      row.append(box);
    }
    const open = directory ? () => browse(false,path) : size > 1048576 ? null : () => run(async () => {
      edit(path,await requestData(content(path) + "&revision=read"),item.protected);
    });
    row.append(open ? button(name + (directory ? "/" : ""),open,false,"name") : element("span",name,"name"));
    if (!directory) row.append(element("span",readable(size),"hint"),button("Baixar",() => download(content(path),name)));
    if (item.protected) {
      row.append(element("span",!dir && inLibrary(name) ? "Volume Docker · pasta local protegida" : "Protegido","hint"));
    }
    const more = button("•••",event => showMenu(event,item,open));
    more.setAttribute("aria-label","Ações de " + name);
    row.oncontextmenu = more.onclick;
    row.append(more);
    return row;
  }

  function worldRow(name, active) {
    const row = element("div","","row entry");
    row.append(element("strong", name, "name"));
    if (active) row.append(element("span","Selecionado","running"));
    else row.append(button("Selecionar", () => change({action:"select", name}), true));
    row.append(button("Exportar", () => download(pack(name), name + (current.edition === "BEDROCK" ? ".mcworld" : ".zip")),true));
    if (!active) row.append(button("Arquivar", () => {
      if (confirm("Arquivar o mundo " + name + " e suas dimensões? Os dados ficarão no disco.")) {
        change({action:"archive",name,confirm:name});
      }
    },true,"danger"));
    return row;
  }

  async function list(showWorlds, path) {
    const data = await requestData(showWorlds ? "/worlds" : "/files?path=" + encodeURIComponent(path));
    selected.clear();
    items = [];
    byId("fileStatus").textContent = "";
    byId("batchTools").hidden = showWorlds || !permissions.useServerFiles || !!data.protected;
    worlds = showWorlds;
    locked = !worlds && data.protected;
    dir = path;
    file = null;
    text.value = "";
    editor.hidden = true;
    byId("browser").hidden = false;
    byId("filesTab").setAttribute("aria-pressed",!worlds);
    byId("worldsTab").setAttribute("aria-pressed",worlds);
    byId("fileTools").hidden = worlds;
    byId("worldTools").hidden = !worlds;
    byId("parentDir").hidden = !dir;
    if (worlds) {
      byId("storagePath").textContent = "Próximo início · " + data.active +
        (data.worlds.includes(data.active) ? "" : " · a gerar");
      entries.replaceChildren(...data.worlds.map(name => worldRow(name, name === data.active)));
    } else {
      breadcrumbs();
      items = data.entries;
      data.entries.sort((a,b) => b.directory - a.directory || names.compare(a.name,b.name));
      entries.replaceChildren(...data.entries.map(fileRow));
    }
    if (!entries.childElementCount) entries.append(element("p",worlds ? "Nenhum mundo gerado ou importado." : "Pasta vazia.","hint"));
    entries.scrollTop = 0;
  }

  function browse(showWorlds,path = "") {
    if (discard()) run(() => list(showWorlds,path));
  }

  function open(showWorlds) {
    pending = locked = false;
    worlds = showWorlds;
    dir = "";
    editor.hidden = byId("browser").hidden = true;
    session = {base:"/servers/" + current.id};
    byId("storageTitle").textContent = current.serverName;
    dialog.showModal();
    browse(worlds);
  }

  byId("openFiles").onclick = () => open(false);
  byId("openWorlds").onclick = () => open(true);
  byId("closeManager").onclick = () => { if (discard()) close(); };
  dialog.oncancel = event => {
    event.preventDefault();
    if (!menu.hidden) hideMenu();
    else if (!pending && discard()) close();
  };
  byId("filesTab").onclick = () => browse(false);
  byId("worldsTab").onclick = () => browse(true);
  byId("parentDir").onclick = () => browse(false,dir.split("/").slice(0,-1).join("/"));
  byId("reloadStorage").onclick = byId("cancelEdit").onclick = () => browse(worlds,dir);
  byId("newFolder").onclick = () => {
    const name = prompt("Nome da pasta");
    if (name) change({action:"mkdir",path:join(name)});
  };
  byId("newFile").onclick = () => {
    const name = prompt("Nome do arquivo");
    if (name) edit(join(name));
  };
  byId("saveFile").onclick = () => run(async () => {
    const blob = new Blob([file.crlf ? text.value.replaceAll("\n","\r\n") : text.value]);
    if (blob.size > 1048576) throw new Error("O editor aceita até 1 MiB.");
    const revision = file.revision ? "&revision=" + file.revision : "";
    await requestData(content(file.path) + revision,blob);
    await list(false,dir);
  }, "Gravando arquivo…");
  byId("newWorld").onclick = () => {
    const name = prompt("Nome do mundo a gerar no próximo início. Use letras, números, espaços, hífen ou sublinhado.");
    if (name) change({action:"create",name});
  };

  async function dropped(roots, files) {
    if (!roots.length || roots.some(entry => !entry)) return files.map(fromInput);
    const result = [];
    let remaining = 10000;
    async function collect(entry, prefix) {
      if (--remaining < 0) throw new Error("A seleção ultrapassa 10 mil itens.");
      const name = prefix + entry.name;
      if (entry.isFile) {
        const file = await new Promise((resolve,reject) => entry.file(resolve,reject));
        result.push({file,name});
      } else if (entry.isDirectory) {
        const reader = entry.createReader();
        for (;;) {
          const children = await new Promise((resolve,reject) => reader.readEntries(resolve,reject));
          if (!children.length) break;
          for (const child of children) await collect(child,name + "/");
        }
      }
    }
    for (const root of roots) await collect(root,"");
    return result;
  }

  function fromInput(file) {
    return {file,name:file.webkitRelativePath || file.name};
  }

  function send(read, world = false) {
    run(async () => {
      const active = session;
      const items = await read();
      if (session !== active) return;
      if (!items.length || items.length > 10000) throw new Error("Escolha de 1 a 10 mil arquivos. Pastas vazias são ignoradas.");
      for (const {file} of items) {
        const limit = world ? 2048 : /\.zip$/i.test(file.name) ? 1024 : 64;
        if (file.size > limit * 1048576) throw new Error(file.name + " excede o limite de " + limit + " MiB.");
      }
      if (world) {
        const name = prompt("Nome do mundo no perfil " + (current.activePack?.name || "original"),items[0].name.replace(/\.(zip|mcworld)$/i,""));
        if (!name) return;
        items[0].name = name;
      }
      try {
        await transfers.send(items.map(({file,name}) => ({file,kind:world ? "world" : "file",name:world ? name : join(name)})));
      } finally {
        if (session === active) await list(world,dir);
      }
    },"Preparando envio…");
  }

  for (const [trigger,input] of [["uploadFile","fileInput"],["uploadFolder","folderInput"],["importWorld","worldInput"]]) {
    byId(trigger).onclick = () => byId(input).click();
    byId(input).onchange = event => {
      const files = Array.from(event.target.files,fromInput);
      event.target.value = "";
      if (files.length && !byId(trigger).disabled) send(() => files,input === "worldInput");
    };
  }
  const drop = byId("uploadFile");
  drop.ondragover = event => {
    event.preventDefault();
    drop.classList.toggle("over",!drop.disabled);
    event.dataTransfer.dropEffect = drop.disabled ? "none" : "copy";
  };
  drop.ondragleave = () => drop.classList.remove("over");
  dialog.ondrop = event => {
    event.preventDefault();
    drop.classList.remove("over");
    if (event.target !== drop || drop.disabled || worlds || !editor.hidden) return;
    const files = Array.from(event.dataTransfer.files);
    const roots = Array.from(event.dataTransfer.items || [],item => item.webkitGetAsEntry?.());
    send(() => dropped(roots,files));
  };
  return {close,update};
})();
