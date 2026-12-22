"use strict";

const transfers = (() => {
  const dialog = byId("transfer");
  const pause = byId("pauseTransfer");
  const cancel = byId("cancelTransfer");
  const note = byId("transferNote");
  const progress = byId("transferProgress");
  const chunk = 4 * 1024 * 1024;
  const format = new Intl.NumberFormat("pt-BR", {maximumFractionDigits:2});
  let active;

  function reset() {
    if (active) {
      active.cancelled = true;
      active.wake?.();
      active = null;
    }
    dialog.close();
    byId("transferName").textContent = note.textContent = "";
  }

  function check(job) {
    if (job.cancelled || active !== job) throw new Error("Envio cancelado.");
  }

  function paused(job, value, reason = "") {
    job.paused = value;
    pause.textContent = value ? "Retomar" : "Pausar";
    note.textContent = value ? reason + " Retome nesta página em até 30 minutos." : "";
    if (!value) job.wake?.();
  }

  pause.onclick = () => paused(active,!active.paused,"Envio pausado após o bloco atual.");
  cancel.onclick = () => {
    active.cancelled = true;
    active.wake?.();
    pause.disabled = cancel.disabled = true;
    note.textContent = "Cancelando…";
  };
  dialog.oncancel = event => { event.preventDefault(); cancel.click(); };

  function show(job, offset) {
    const value = job.sent + offset;
    progress.value = value;
    byId("transferStats").textContent = Math.floor(100 * value / progress.max) + "% · " +
      format.format(value / 1048576) + " de " + format.format(job.total / 1048576) + " MiB";
  }

  async function waitForUser(job) {
    await new Promise(resolve => { job.wake = resolve; });
    job.wake = null;
    check(job);
  }

  async function finish(job, control) {
    let confirmation, recover = false;
    for (;;) {
      pause.disabled = cancel.disabled = true;
      note.textContent = "Validando e salvando…";
      try {
        if (recover) {
          const status = await control("status");
          check(job);
          if (status.finished) return null;
        }
        const result = await control("finish",confirmation);
        if (result == null) throw new Error("Resposta incompleta.");
        return result;
      } catch (error) {
        check(job);
        const info = error.details;
        if (error.status === 409 && info?.confirmation && Array.isArray(info.worlds)) {
          confirmation = info.confirmation;
          paused(job,true,"O complemento já está referenciado. Reinstalá-lo pode ativar scripts nos seguintes mundos:\n" +
            info.worlds.join("\n") + "\nConfirme apenas se confiar no arquivo.");
          pause.textContent = "Confirmar reinstalação";
        } else {
          if (recover && error.status === 404) {
            throw new Error("Não foi possível confirmar a conclusão. Confira o destino antes de enviar novamente.");
          }
          if (error.status && !info?.retryable && ![408,429,500,502,503,504].includes(error.status)) throw error;
          paused(job,true,(error.status ? error.message : "A resposta foi interrompida.") +
            " Tente novamente para verificar se o envio já foi concluído.");
          pause.textContent = "Tentar novamente";
        }
        pause.disabled = cancel.disabled = false;
        await waitForUser(job);
        recover = true;
      }
    }
  }

  async function upload(job, {kind,name,file}) {
    const {size} = file;
    byId("transferName").textContent = name;
    show(job,0);
    const {id} = await request(job.url,{action:"start",kind,name,size});
    const control = (action,confirmation) => request(job.url,{action,id,confirmation});
    let offset = 0;
    try {
      while (offset < size || job.paused) {
        check(job);
        try {
          if (job.paused) {
            await waitForUser(job);
            // A lost response can leave a complete block on the server.
            offset = (await control("status")).offset;
          } else {
            const path = job.url + "?id=" + encodeURIComponent(id) + "&offset=" + offset;
            offset = (await request(path,file.slice(offset,offset + chunk))).offset;
          }
          check(job);
          show(job,offset);
        } catch (error) {
          check(job);
          if (error.status && ![408,409,429,500,502,503,504].includes(error.status)) throw error;
          paused(job,true,error.status ? error.message : "A conexão foi interrompida.");
        }
      }
      check(job);
      const result = await finish(job,control);
      check(job);
      job.sent += size;
      job.completed++;
      return result;
    } catch (error) {
      if (active === job) control("cancel").catch(() => {});
      throw error;
    }
  }

  async function send(items) {
    if (active) throw new Error("Já existe um envio em andamento.");
    const job = {url:"/servers/" + current.id + "/uploads",completed:0,sent:0,
      total:items.reduce((sum,item) => sum + item.file.size,0)};
    active = job;
    progress.max = job.total || 1;
    dialog.showModal();
    try {
      for (const item of items) {
        check(job);
        byId("transferTitle").textContent = "Enviando " + (job.completed + 1) + " de " + items.length;
        pause.disabled = cancel.disabled = false;
        paused(job,false);
        const result = await upload(job,item);
        if (items.length === 1) return result;
      }
    } catch (error) {
      const count = items.length === 1 ? "" : " " + job.completed + " de " + items.length + " concluídos.";
      throw new Error(error.message + count);
    } finally {
      if (active === job) reset();
    }
  }

  return {send,reset};
})();
