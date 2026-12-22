import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  cancelJob,
  enqueueBatch,
  enqueueJob,
  formatBytes,
  formatDuration,
  mediaProbe,
  parseTime,
  pickFiles,
  pickMedia,
  pickSavePath,
  type Job,
  type JobProgress,
  type MediaAction,
  type MediaInfo,
} from "./api";
import { IconCheck, IconFilm, IconFolder, IconMusic, IconScissors } from "./icons";
import { PresetBar } from "./PresetBar";
import type { Incoming } from "./FotoView";

type Mode = "audio" | "video" | "cortes";

const AUDIO_TARGETS = [
  { id: "mp3", label: "MP3", note: "192 kbps" },
  { id: "wav", label: "WAV", note: "PCM 16 bits" },
  { id: "flac", label: "FLAC", note: "Sem perda" },
  { id: "ogg", label: "OGG", note: "Vorbis" },
  { id: "m4a", label: "M4A", note: "AAC 192 kbps" },
  { id: "opus", label: "OPUS", note: "128 kbps" },
];

const VIDEO_TARGETS = [
  { id: "mp4", label: "MP4", note: "H.264 + AAC" },
  { id: "mkv", label: "MKV", note: "H.264 + AAC" },
  { id: "mov", label: "MOV", note: "H.264 + AAC" },
  { id: "avi", label: "AVI", note: "H.264 + AAC" },
  { id: "webm", label: "WEBM", note: "VP9 + Opus" },
];

const EMPTY: Record<Mode, { title: string; sub: string }> = {
  audio: { title: "Arraste um áudio aqui", sub: "MP3, WAV, FLAC, OGG, M4A ou OPUS" },
  video: { title: "Arraste um vídeo aqui", sub: "MP4, MKV, AVI, MOV ou WEBM" },
  cortes: { title: "Arraste um áudio ou vídeo aqui", sub: "Corte por tempo, sem reencode" },
};

const LABELS: Record<Mode, string> = { audio: "Áudio", video: "Vídeo", cortes: "Cortes" };

function targetsOf(mode: Mode) {
  return mode === "video" ? VIDEO_TARGETS : AUDIO_TARGETS;
}

/** Formato sugerido: o primeiro diferente do original. */
function defaultTarget(mode: Mode, info: MediaInfo): string {
  const list = targetsOf(mode);
  const src = info.name.split(".").pop()?.toLowerCase() ?? "";
  return (list.find((t) => t.id !== src) ?? list[0]).id;
}

export function MediaView({
  mode,
  incoming,
  dragging,
  onQueued,
}: {
  mode: Mode;
  incoming?: Incoming;
  dragging: boolean;
  onQueued?: () => void;
}) {
  const [info, setInfo] = useState<MediaInfo | null>(null);
  const [target, setTarget] = useState("mp3");
  const [start, setStart] = useState("00:00");
  const [end, setEnd] = useState("00:00");
  const [frameAt, setFrameAt] = useState("00:00");
  const [job, setJob] = useState<Job | null>(null);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const apply = useCallback(
    (next: MediaInfo) => {
      setInfo(next);
      setJob(null);
      setActiveId(null);
      setError(null);
      if (mode !== "cortes") setTarget(defaultTarget(mode, next));
      setStart("00:00");
      setEnd(formatDuration(next.duration));
      setFrameAt("00:00");
    },
    [mode],
  );

  const openPath = useCallback(
    async (path: string) => {
      setError(null);
      try {
        apply(await mediaProbe(path));
      } catch (e) {
        setError(String(e));
      }
    },
    [apply],
  );

  useEffect(() => {
    if (incoming) void openPath(incoming.path);
  }, [incoming, openPath]);

  // Atualiza o trabalho ativo pelos eventos do backend.
  useEffect(() => {
    if (!activeId) return;
    let disposed = false;
    const offs: (() => void)[] = [];
    const keep = (fn: () => void) => {
      if (disposed) fn();
      else offs.push(fn);
    };
    listen<JobProgress>("job-progress", (e) => {
      if (e.payload.id !== activeId) return;
      setJob((j) => (j && j.id === activeId ? { ...j, progress: e.payload.progress } : j));
    }).then(keep);
    listen<Job>("job-update", (e) => {
      if (e.payload.id !== activeId) return;
      setJob(e.payload);
      if (e.payload.status !== "running") setActiveId(null);
    }).then(keep);
    return () => {
      disposed = true;
      offs.forEach((fn) => fn());
    };
  }, [activeId]);

  const pick = useCallback(async () => {
    setError(null);
    try {
      const next = await pickMedia(mode === "cortes" ? "cut" : mode);
      if (next) apply(next);
    } catch (e) {
      setError(String(e));
    }
  }, [mode, apply]);

  const run = useCallback(
    async (action: MediaAction) => {
      if (!info || activeId) return;
      setError(null);
      setJob(null);
      // Pede onde salvar antes de iniciar a conversão.
      const stem = info.name.replace(/\.[^.]+$/, "");
      const ext = info.name.split(".").pop()?.toLowerCase() ?? "";
      let suggested = "";
      let saveKind: "image" | "audio" | "video" | "text" = info.kind === "video" ? "video" : "audio";
      switch (action.kind) {
        case "audio":
          suggested = `${stem}.${action.target}`;
          saveKind = "audio";
          break;
        case "video":
          suggested = `${stem}.${action.target}`;
          saveKind = "video";
          break;
        case "extract":
          suggested = `${stem}.mp3`;
          saveKind = "audio";
          break;
        case "mute":
          suggested = `${stem}_mudo.${ext || "mp4"}`;
          saveKind = "video";
          break;
        case "cut":
          suggested = `${stem}_corte.${ext}`;
          saveKind = info.kind === "video" ? "video" : "audio";
          break;
        case "frame":
          suggested = `${stem}_frame.jpg`;
          saveKind = "image";
          break;
        case "transcribe":
          suggested = `${stem}.txt`;
          saveKind = "text";
          break;
      }
      let output: string | null = null;
      try {
        output = await pickSavePath(suggested, saveKind);
      } catch (e) {
        setError(String(e));
        return;
      }
      if (!output) return; // usuário cancelou
      try {
        const created = await enqueueJob(info.path, action, output);
        setJob(created);
        setActiveId(created.id);
      } catch (e) {
        setError(String(e));
      }
    },
    [info, activeId],
  );

  const cancel = useCallback(() => {
    if (activeId) void cancelJob(activeId);
  }, [activeId]);

  const cutStart = parseTime(start);
  const cutEnd = parseTime(end);
  const cutLength =
    cutStart !== null && cutEnd !== null && cutEnd > cutStart ? cutEnd - cutStart : null;

  const doCut = () => {
    if (!info) return;
    if (cutStart === null || cutEnd === null) {
      setError("Use o formato mm:ss ou h:mm:ss.");
      return;
    }
    if (cutEnd <= cutStart) {
      setError("O fim precisa ser maior que o início.");
      return;
    }
    if (info.duration > 0 && cutEnd > info.duration + 0.05) {
      setError(`O fim passa da duração (${formatDuration(info.duration)}).`);
      return;
    }
    void run({ kind: "cut", start: cutStart, end: cutEnd });
  };

  // Lote: mesma ação para vários arquivos; todos vão para a aba Fila.
  const batch = useCallback(async () => {
    if (activeId) return;
    setError(null);
    const action: MediaAction =
      mode === "video" ? { kind: "video", target } : { kind: "audio", target };
    try {
      const paths = await pickFiles(mode === "video" ? "video" : "audio");
      if (!paths.length) return;
      await enqueueBatch(paths.map((p) => ({ path: p, action })));
      onQueued?.();
    } catch (e) {
      setError(String(e));
    }
  }, [activeId, mode, target, onQueued]);

  const cutBatch = () => {
    if (!info || activeId) return;
    if (cutStart === null || cutEnd === null) {
      setError("Use o formato mm:ss ou h:mm:ss.");
      return;
    }
    if (cutEnd <= cutStart) {
      setError("O fim precisa ser maior que o início.");
      return;
    }
    if (info.duration > 0 && cutEnd > info.duration + 0.05) {
      setError(`O fim passa da duração (${formatDuration(info.duration)}).`);
      return;
    }
    setError(null);
    const action: MediaAction = { kind: "cut", start: cutStart, end: cutEnd };
    void (async () => {
      try {
        const paths = await pickFiles("cut");
        if (!paths.length) return;
        await enqueueBatch(paths.map((p) => ({ path: p, action })));
        onQueued?.();
      } catch (e) {
        setError(String(e));
      }
    })();
  };

  const extractFrame = () => {
    if (!info || activeId) return;
    const t = parseTime(frameAt);
    if (t === null) {
      setError("Use o formato mm:ss ou h:mm:ss.");
      return;
    }
    if (info.duration > 0 && t > info.duration) {
      setError(`O tempo passa da duração (${formatDuration(info.duration)}).`);
      return;
    }
    void run({ kind: "frame", time: t });
  };

  const isVideo = info?.kind === "video";
  const targetLabel = targetsOf(mode).find((f) => f.id === target)?.label ?? "";
  const busy = activeId !== null;

  return (
    <section className={info ? "work loaded" : "work empty"} aria-label={LABELS[mode]}>
      {info ? (
        <>
          <div className="preview">
            {isVideo && info.preview ? (
              <img src={info.preview} alt={`Quadro do vídeo ${info.name}`} />
            ) : (
              <div className="audio-figure">
                <IconMusic size={20} />
                <strong>{formatDuration(info.duration)}</strong>
                <span>duração</span>
              </div>
            )}
          </div>
          <aside className="panel">
            <p className="file-name" title={info.path}>
              {info.name}
            </p>
            <dl className="facts">
              <div>
                <dt>Duração</dt>
                <dd>{formatDuration(info.duration)}</dd>
              </div>
              <div>
                <dt>Tamanho</dt>
                <dd>{formatBytes(info.size)}</dd>
              </div>
              {info.width && info.height ? (
                <div>
                  <dt>Dimensões</dt>
                  <dd>
                    {info.width} × {info.height}
                  </dd>
                </div>
              ) : null}
              {info.videoCodec ? (
                <div>
                  <dt>Vídeo</dt>
                  <dd>{info.videoCodec.toUpperCase()}</dd>
                </div>
              ) : null}
              {info.audioCodec ? (
                <div>
                  <dt>Áudio</dt>
                  <dd>{info.audioCodec.toUpperCase()}</dd>
                </div>
              ) : null}
            </dl>

            {mode !== "cortes" && (
              <div className="convert">
                <p className="label">Converter para</p>
                <div className="formats" role="radiogroup" aria-label="Formato de saída">
                  {targetsOf(mode).map((f) => (
                    <button
                      key={f.id}
                      role="radio"
                      aria-checked={f.id === target}
                      className={f.id === target ? "format selected" : "format"}
                      disabled={busy}
                      onClick={() => {
                        setTarget(f.id);
                        setJob(null);
                      }}
                    >
                      <span className="radio" aria-hidden="true" />
                      <span className="format-name">{f.label}</span>
                      <span className="format-note">{f.note}</span>
                    </button>
                  ))}
                </div>
                <button
                  className="btn primary wide"
                  disabled={busy}
                  onClick={() =>
                    void run(
                      mode === "video"
                        ? { kind: "video", target }
                        : { kind: "audio", target },
                    )
                  }
                >
                  Converter para {targetLabel}
                </button>
                <button
                  className="btn secondary wide"
                  disabled={busy}
                  onClick={() => void batch()}
                >
                  Converter em lote
                </button>
                {mode === "audio" && (
                  <button
                    className="btn secondary wide"
                    disabled={busy}
                    title="Gera .txt e .srt com o Whisper local (baixa o Whisper no primeiro uso)"
                    onClick={() => void run({ kind: "transcribe" })}
                  >
                    Transcrever para texto
                  </button>
                )}
              </div>
            )}

            {mode !== "cortes" && (
              <PresetBar
                kind={mode}
                target={target}
                onApply={(t) => {
                  setTarget(t);
                  setJob(null);
                }}
              />
            )}

            {mode === "video" && (
              <div className="convert">
                <p className="label">Outras ações</p>
                <button
                  className="btn secondary wide"
                  disabled={busy}
                  onClick={() => void run({ kind: "extract" })}
                >
                  Extrair áudio (MP3)
                </button>
                <button
                  className="btn secondary wide"
                  disabled={busy}
                  onClick={() => void run({ kind: "mute" })}
                >
                  Remover áudio
                </button>
                <button
                  className="btn secondary wide"
                  disabled={busy}
                  title="Gera .txt e .srt com o Whisper local (baixa o Whisper no primeiro uso)"
                  onClick={() => void run({ kind: "transcribe" })}
                >
                  Transcrever para texto
                </button>
                <div className="frame-row">
                  <label className="time-field">
                    <span>Frame em</span>
                    <input
                      className="time"
                      value={frameAt}
                      onChange={(e) => setFrameAt(e.target.value)}
                      spellCheck={false}
                      disabled={busy}
                    />
                  </label>
                  <button className="btn secondary" disabled={busy} onClick={extractFrame}>
                    Extrair frame
                  </button>
                </div>
              </div>
            )}

            {mode === "cortes" && (
              <div className="convert">
                <p className="label">Cortar</p>
                <div className="times">
                  <label className="time-field">
                    <span>Início</span>
                    <input
                      className="time"
                      value={start}
                      onChange={(e) => setStart(e.target.value)}
                      spellCheck={false}
                      disabled={busy}
                    />
                  </label>
                  <label className="time-field">
                    <span>Fim</span>
                    <input
                      className="time"
                      value={end}
                      onChange={(e) => setEnd(e.target.value)}
                      spellCheck={false}
                      disabled={busy}
                    />
                  </label>
                </div>
                <p className="hint">
                  {cutLength !== null
                    ? `Corte de ${formatDuration(cutLength)} · cópia direta, sem reencode`
                    : "Use mm:ss ou h:mm:ss"}
                </p>
                <button className="btn primary wide" disabled={busy} onClick={doCut}>
                  Cortar
                </button>
                <button className="btn secondary wide" disabled={busy} onClick={cutBatch}>
                  Cortar em lote
                </button>
              </div>
            )}

            {job && job.status === "running" && (
              <div className="progress" role="status">
                <div className="progress-head">
                  <span>{job.label}</span>
                  <span className="pct">{Math.round(job.progress * 100)}%</span>
                </div>
                <div className="bar">
                  <span style={{ transform: `scaleX(${job.progress})` }} />
                </div>
                <button className="btn quiet wide" onClick={cancel}>
                  Cancelar
                </button>
              </div>
            )}
            {job && job.status === "done" && (
              <p className="result" role="status" title={job.output ?? undefined}>
                <IconCheck size={16} />
                <span>
                  Salvo como {job.name} · {formatBytes(job.size ?? 0)}
                </span>
              </p>
            )}
            {job && job.status === "failed" && (
              <p className="error" role="alert">
                {job.error ?? "Falha na operação."}
              </p>
            )}
            {job && job.status === "cancelled" && <p className="note">Cancelado.</p>}
            {error && (
              <p className="error" role="alert">
                {error}
              </p>
            )}
            <div className="panel-foot">
              <button className="btn quiet" onClick={pick} disabled={busy}>
                Abrir outro arquivo
              </button>
            </div>
          </aside>
        </>
      ) : (
        <div className="drop-empty">
          {mode === "audio" ? (
            <IconMusic size={28} />
          ) : mode === "video" ? (
            <IconFilm size={28} />
          ) : (
            <IconScissors size={28} />
          )}
          <p className="empty-title">{EMPTY[mode].title}</p>
          <p className="empty-sub">{EMPTY[mode].sub}</p>
          <button className="btn primary" onClick={pick}>
            Escolher arquivo
          </button>
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
        </div>
      )}
      {dragging && (
        <div className="drag-veil" aria-hidden="true">
          <IconFolder size={28} />
          <p>Solte para abrir</p>
        </div>
      )}
    </section>
  );
}
