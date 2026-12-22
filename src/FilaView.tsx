import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { baseName, cancelJob, jobList, revealOutput, type Job, type JobProgress } from "./api";
import { IconCheck, IconList } from "./icons";

/** Aba Fila: histórico da sessão, progresso ao vivo e cancelar. */
export function FilaView() {
  const [jobs, setJobs] = useState<Job[]>([]);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    let disposed = false;
    const offs: (() => void)[] = [];
    const keep = (fn: () => void) => {
      if (disposed) fn();
      else offs.push(fn);
    };
    jobList()
      .then((list) => {
        if (!disposed) setJobs(list);
      })
      .catch(() => undefined)
      .finally(() => {
        if (!disposed) setLoaded(true);
      });
    listen<Job>("job-update", (e) => {
      setJobs((prev) => {
        const i = prev.findIndex((j) => j.id === e.payload.id);
        if (i < 0) return [...prev, e.payload];
        const next = prev.slice();
        next[i] = e.payload;
        return next;
      });
    }).then(keep);
    listen<JobProgress>("job-progress", (e) => {
      setJobs((prev) =>
        prev.map((j) => (j.id === e.payload.id ? { ...j, progress: e.payload.progress } : j)),
      );
    }).then(keep);
    return () => {
      disposed = true;
      offs.forEach((fn) => fn());
    };
  }, []);

  const active = jobs.filter((j) => j.status === "running" || j.status === "pending").length;

  return (
    <section className={jobs.length === 0 ? "work queue empty" : "work queue"} aria-label="Fila">
      {jobs.length === 0 ? (
        <div className="drop-empty">
          <IconList size={28} />
          <p className="empty-title">{loaded ? "A fila está vazia" : "Carregando…"}</p>
          <p className="empty-sub">
            Use "Converter em lote" em Áudio, Vídeo ou Cortes para colocar vários arquivos aqui
          </p>
        </div>
      ) : (
        <div className="queue-body">
          <div className="queue-head">
            <span>Fila</span>
            <span className="pct">
              {active} em andamento · {jobs.length} no total
            </span>
          </div>
          <ul className="queue-list">
            {jobs.map((job) => (
              <li key={job.id} className="queue-row">
                <span className={`q-status ${job.status}`} aria-hidden="true" />
                <div className="q-main">
                  <div className="q-line">
                    <span className="q-label">{job.label}</span>
                    <span className="q-input" title={job.input}>
                      {baseName(job.input)}
                    </span>
                  </div>
                  {job.status === "running" && (
                    <div className="bar">
                      <span style={{ transform: `scaleX(${job.progress})` }} />
                    </div>
                  )}
                  {job.status === "done" && (
                    <p className="q-note">
                      <IconCheck size={14} />
                      <span>Salvo como {job.name}</span>
                    </p>
                  )}
                  {job.status === "failed" && (
                    <p className="q-note err">{job.error ?? "Falha na operação."}</p>
                  )}
                  {job.status === "cancelled" && <p className="q-note">Cancelado</p>}
                  {job.status === "pending" && <p className="q-note">Na fila</p>}
                </div>
                {(job.status === "pending" || job.status === "running") && (
                  <div className="q-side">
                    {job.status === "running" && (
                      <span className="pct">{Math.round(job.progress * 100)}%</span>
                    )}
                    <button className="btn quiet small" onClick={() => void cancelJob(job.id)}>
                      Cancelar
                    </button>
                  </div>
                )}
                {job.status === "done" && job.output && (
                  <div className="q-side">
                    <button
                      className="btn quiet small"
                      title={job.output}
                      onClick={() => void revealOutput(job.output!)}
                    >
                      Abrir pasta
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
