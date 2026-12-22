"use strict";

(() => {
  const dialog = byId("audit");
  const form = byId("auditFilter");
  const entries = byId("auditEntries");
  const next = byId("nextAudit");
  const previous = byId("previousAudit");
  let filters, cursors, last, ticket = 0;

  async function load() {
    const requestId = ++ticket;
    const query = new URLSearchParams(filters);
    if (cursors.length) query.set("before", cursors.at(-1));
    next.disabled = previous.disabled = true;
    entries.textContent = "Consultando…";
    try {
      const result = await request("/audit-logs?" + query);
      if (!dialog.open || ticket !== requestId) return;
      entries.replaceChildren(...result.entries.map(row => {
        const time = new Date(row.at * 1000).toLocaleString("pt-BR");
        const label = row.action.replace("{id}", row.resource || "{id}");
        const created = row.server && !row.action.includes("/servers/{id}") ? " → " + row.server : "";
        const item = element("p", label + created + " · HTTP " + row.metadata.status);
        item.append(element("span", [time, row.actor || "Não autenticado", row.ip].filter(Boolean).join(" · "), "hint"));
        return item;
      }));
      if (!result.entries.length) entries.textContent = "Nenhum registro encontrado.";
      entries.scrollTop = 0;
      last = result.entries.at(-1)?.id;
      next.disabled = !result.more;
    } catch (error) {
      if (ticket === requestId) entries.textContent = error.message;
    } finally {
      if (ticket === requestId) previous.disabled = !cursors.length;
    }
  }

  function filter() {
    filters = new URLSearchParams();
    for (const [key, value] of new FormData(form)) {
      if (!value.trim()) continue;
      filters.set(key, key === "from" || key === "until" ? Math.floor(new Date(value).getTime()/1000) : value.trim());
    }
    cursors = [];
    load();
  }
  byId("openAudit").onclick = () => {
    if (!admin) return;
    dialog.showModal();
    filter();
  };
  byId("closeAudit").onclick = () => dialog.close();
  form.onsubmit = event => { event.preventDefault(); filter(); };
  previous.onclick = () => { cursors.pop(); load(); };
  next.onclick = () => { cursors.push(last); load(); };
  dialog.onclose = () => {
    ticket++;
    entries.replaceChildren();
    form.reset();
    filters = null;
  };
})();
