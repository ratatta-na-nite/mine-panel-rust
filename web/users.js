"use strict";

(() => {
  const dialog = byId("users");
  const directory = byId("userDirectory");
  const list = byId("userList");
  const search = byId("userSearch");
  const create = byId("addUser");
  const edit = byId("editAccess");
  const fields = edit.elements;
  const message = byId("usersMessage");
  const labels = {
    viewLogs: "Ver logs",
    useConsole: "Enviar comandos",
    viewServerFiles: "Ver arquivos",
    useServerFiles: "Editar arquivos",
    changeServerVersion: "Alterar versão"
  };
  let users = [], servers = [], session;

  function notify(text, error = false) {
    message.textContent = text;
    message.dataset.error = error;
    dialog.scrollTop = 0;
  }

  function show(view, note = "") {
    for (const section of [directory, create, edit]) section.hidden = section !== view;
    create.reset();
    notify(note);
  }

  function render() {
    const term = search.value.trim().toLowerCase();
    list.replaceChildren();
    for (const user of users) {
      if (![user.username, user.email].some(value => value?.toLowerCase().includes(term))) continue;
      const owner = user.role === "ADMIN";
      const count = user.access.serverAccess.length;
      const scope = user.access.permissions.accessAllServers ? "Todos os servidores"
        : count ? count + (count === 1 ? " servidor" : " servidores") : "Sem servidores";
      const row = entryRow(user.username, [user.email, owner ? "Administrador" : scope].filter(Boolean).join(" · "));
      row.append(element("span", user.isActive ? "Ativa" : "Inativa", user.isActive ? "state" : "state off"));
      if (admin && !owner) {
        const button = element("button", "Acessos", "secondary");
        button.setAttribute("aria-label", "Editar acessos de " + user.username);
        button.onclick = () => editUser(user);
        row.append(button);
      }
      list.append(row);
    }
    if (!list.childElementCount) list.append(element("p", "Nenhum usuário encontrado.", "hint"));
  }

  function home(note = "") {
    search.value = "";
    render();
    show(directory, note);
    search.focus();
  }

  byId("openUsers").onclick = async () => {
    const ticket = session = {};
    show(null, "Carregando usuários…");
    dialog.showModal();
    try {
      const result = await Promise.all([request("/users"), admin ? request("/servers") : []]);
      if (session !== ticket || !dialog.open) return;
      [users, servers] = result;
      home();
    } catch (error) {
      if (session === ticket) notify(error.message, true);
    }
  };
  byId("closeUsers").onclick = () => dialog.close();
  dialog.onclose = () => {
    session = null;
    users = servers = [];
    edit.inert = create.inert = false;
    search.value = "";
    edit.onsubmit = fields.accessAllServers.onchange = null;
    for (const id of ["userList", "serverGrants", "defaultRights", "accessName"]) byId(id).replaceChildren();
    edit.reset();
    show(null);
  };
  search.oninput = render;
  byId("newUser").onclick = () => {
    show(create);
    create.elements.username.focus();
  };
  for (const form of [create, edit]) form.querySelector('[type="button"]').onclick = () => home();

  async function submit(form, action, done) {
    const ticket = session;
    form.inert = true;
    try {
      const result = await action();
      if (ticket === session && dialog.open) done(result);
    } catch (error) {
      if (ticket === session && dialog.open) notify(error.message, true);
    } finally {
      if (ticket === session) form.inert = false;
    }
  }

  create.onsubmit = event => {
    event.preventDefault();
    const data = Object.fromEntries(new FormData(create));
    if (!data.email) delete data.email;
    submit(create, () => request("/users", data), user => {
      users.push(user);
      if (admin) editUser(user, "Conta criada. Selecione os servidores e salve os acessos.");
      else home("Conta criada sem acesso a servidores.");
    });
  };

  function checkbox(parent, title, checked) {
    const label = document.createElement("label");
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = checked;
    label.append(input, title);
    parent.append(label);
    return input;
  }

  function rights(container, enabled) {
    container.replaceChildren();
    const inputs = {};
    for (const [key, title] of Object.entries(labels)) {
      inputs[key] = checkbox(container, title, enabled.includes(key));
    }
    inputs.useServerFiles.onchange = () => {
      if (inputs.useServerFiles.checked) inputs.viewServerFiles.checked = true;
    };
    inputs.viewServerFiles.onchange = () => {
      if (!inputs.viewServerFiles.checked) inputs.useServerFiles.checked = false;
    };
    return () => Object.keys(labels).filter(key => inputs[key].checked);
  }

  function serverRow(server, access, defaults) {
    const box = element("fieldset", "", "scope");
    const name = server.serverName + " (" + server.id + ")";
    box.setAttribute("aria-label", name);
    const header = element("div", "", "row");
    let explicit = access.serverAccess.includes(server.id);
    const allow = checkbox(header, name, explicit);
    const overrides = access.serverPermissions;
    const custom = checkbox(header, "Personalizar", Object.hasOwn(overrides, server.id));
    const options = element("div", "", "rights");
    box.append(header, options);
    byId("serverGrants").append(box);
    let read = custom.checked ? rights(options, overrides[server.id]) : null;
    const update = () => {
      const all = fields.accessAllServers.checked;
      allow.checked = all || explicit;
      allow.disabled = all;
      custom.parentElement.hidden = !allow.checked;
      options.hidden = custom.parentElement.hidden || !custom.checked;
      if (custom.checked && !read) read = rights(options, defaults());
    };
    allow.onchange = () => {
      explicit = allow.checked;
      update();
    };
    custom.onchange = update;
    update();
    return {id: server.id, update, explicit: () => explicit,
      override: () => allow.checked && custom.checked ? read() : null};
  }

  function editUser(user, note = "") {
    show(edit, note);
    const {access} = user;
    byId("accessName").textContent = "Acessos de " + user.username;
    fields.isActive.checked = user.isActive;
    fields.manageUsers.checked = access.permissions.manageUsers;
    fields.accessAllServers.checked = access.permissions.accessAllServers;
    const defaults = rights(byId("defaultRights"), Object.keys(labels).filter(key => access.permissions[key]));
    byId("serverGrants").replaceChildren();
    const rows = servers.map(server => serverRow(server, access, defaults));
    if (!rows.length) byId("serverGrants").append(element("p", "Nenhum servidor cadastrado.", "hint"));
    fields.accessAllServers.onchange = () => rows.forEach(row => row.update());
    edit.onsubmit = event => {
      event.preventDefault();
      const isActive = fields.isActive.checked;
      if (user.isActive && !isActive && !confirm("Desativar " + user.username + " e encerrar todas as sessões desta conta?")) return;
      const accessAllServers = fields.accessAllServers.checked;
      const selected = defaults();
      const permissions = Object.fromEntries(Object.keys(labels).map(key => [key, selected.includes(key)]));
      const patch = {
        accessRevision: user.accessRevision, isActive,
        permissions: {...permissions, accessAllServers, manageUsers: fields.manageUsers.checked},
        serverAccess: rows.filter(row => row.explicit()).map(row => row.id),
        serverPermissions: Object.fromEntries(rows.map(row => [row.id, row.override()]).filter(([, rights]) => rights !== null))
      };
      submit(edit, () => request("/users/" + user.id + "/access", patch, "PATCH"), result => {
        users[users.indexOf(user)] = result;
        home("Acessos de " + result.username + " salvos.");
      });
    };
    fields.isActive.focus();
  }
})();
