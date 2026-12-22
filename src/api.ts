import { invoke } from "@tauri-apps/api/core";

export type AppInfo = {
  version: string;
  ffmpeg: boolean;
  ffprobe: boolean;
};

export type ImageFormat = "jpg" | "png" | "webp";

export type ImageInfo = {
  path: string;
  name: string;
  format: string;
  width: number;
  height: number;
  size: number;
  /** Data URL da prévia (menor que o original). */
  preview: string;
};

export type ConvertResult = {
  path: string;
  name: string;
  format: string;
  width: number;
  height: number;
  size: number;
};

export type MediaKind = "audio" | "video";

export type MediaInfo = {
  path: string;
  name: string;
  kind: MediaKind;
  /** Duração em segundos (0 quando o FFprobe não informa). */
  duration: number;
  size: number;
  width: number | null;
  height: number | null;
  videoCodec: string | null;
  audioCodec: string | null;
  /** Miniatura em data URL (só para vídeo). */
  preview: string | null;
};

export type MediaAction =
  | { kind: "audio"; target: string }
  | { kind: "extract" }
  | { kind: "mute" }
  | { kind: "video"; target: string }
  | { kind: "cut"; start: number; end: number }
  | { kind: "frame"; time: number }
  | { kind: "transcribe" };

export type Preset = {
  id: string;
  kind: "image" | "audio" | "video";
  name: string;
  target: string;
};

export type JobStatus = "pending" | "running" | "done" | "failed" | "cancelled";

export type Job = {
  id: string;
  action: string;
  label: string;
  input: string;
  status: JobStatus;
  progress: number;
  output: string | null;
  name: string | null;
  size: number | null;
  error: string | null;
};

export type JobProgress = { id: string; progress: number };

export type FfmpegProgress = { received: number; total: number };

export type UpdateInfo = {
  current: string;
  latest: string;
  available: boolean;
  url: string | null;
  shaUrl: string | null;
};

/** Versão do app e se o FFmpeg/FFprobe foram encontrados (sidecar ou PATH). */
export const appInfo = () => invoke<AppInfo>("app_info");

/** Abre o explorador e inspeciona a imagem escolhida. `null` = cancelado. */
export const pickImage = () => invoke<ImageInfo | null>("pick_image");

/** Inspeciona uma imagem pelo caminho (usado no drag & drop). */
export const inspectImage = (path: string) => invoke<ImageInfo>("inspect_image", { path });

/** Converte a imagem e grava o resultado no caminho indicado (ou ao lado do original se omitido). */
export const convertImage = (path: string, format: ImageFormat, output?: string) =>
  invoke<ConvertResult>("convert_image", { path, format, output });

/** Abre o explorador filtrado: "audio", "video" ou "cut" (áudio e vídeo). */
export const pickMedia = (kind: "audio" | "video" | "cut") =>
  invoke<MediaInfo | null>("pick_media", { kind });

/** Lê o arquivo com o FFprobe (tipo, duração, codecs e prévia do vídeo). */
export const mediaProbe = (path: string) => invoke<MediaInfo>("media_probe", { path });

/** Abre o explorador com seleção múltipla. Lista vazia = cancelado. */
export const pickFiles = (kind: "image" | "audio" | "video" | "cut") =>
  invoke<string[]>("pick_files", { kind });

/** Abre o diálogo "Salvar como" e devolve o caminho escolhido (ou null se cancelado). */
export const pickSavePath = (defaultName: string, kind: "image" | "audio" | "video" | "text") =>
  invoke<string | null>("pick_save_path", { defaultName, kind });

/** Entra na fila com um arquivo. `output` é o caminho de destino (opcional). */
export const enqueueJob = (path: string, action: MediaAction, output?: string) =>
  invoke<Job>("enqueue_job", { request: { path, action, output } });

/** Entra na fila com vários arquivos de uma vez (até 2 rodam juntos). */
export const enqueueBatch = (requests: { path: string; action: MediaAction; output?: string }[]) =>
  invoke<Job[]>("enqueue_batch", { requests });

/** Histórico da fila nesta sessão. */
export const jobList = () => invoke<Job[]>("job_list");

/** Pede o cancelamento de um trabalho. `false` se ele já terminou. */
export const cancelJob = (id: string) => invoke<boolean>("cancel_job", { id });

/** Arquivo aberto por argumento (menu de contexto do Explorer). */
export const initialFile = () => invoke<string | null>("initial_file");

/** Consulta a última release do GitHub (sem instalar). */
export const updateCheck = () => invoke<UpdateInfo>("update_check");

/** Baixa o FFmpeg/FFprobe no primeiro uso (quando não estão no PATH). */
export const ensureFfmpeg = () => invoke<boolean>("ensure_ffmpeg");

/** Mostra o arquivo de saída selecionado no Explorador. */
export const revealOutput = (path: string) => invoke<void>("reveal_output", { path });

/** Fluxo de atualização com caixas de diálogo: consulta, baixa, troca o exe e reinicia. */
export const updateRun = () => invoke<void>("update_run");

/** Presets de conversão salvos em %APPDATA%. */
export const presetsList = () => invoke<Preset[]>("presets_list");
export const presetSave = (name: string, kind: string, target: string) =>
  invoke<Preset>("preset_save", { name, kind, target });
export const presetDelete = (id: string) => invoke<void>("preset_delete", { id });

const IMAGE_EXT = ["jpg", "jpeg", "png", "webp"];
const AUDIO_EXT = ["mp3", "wav", "flac", "ogg", "m4a", "opus", "aac", "wma"];
const VIDEO_EXT = ["mp4", "mkv", "avi", "mov", "webm", "flv", "m4v"];

/** Último trecho do caminho (nome do arquivo). */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Classifica o arquivo pela extensão (para saber onde o drop cai). */
export function mediaTypeOf(path: string): "image" | "audio" | "video" | null {
  const name = baseName(path);
  const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  if (IMAGE_EXT.includes(ext)) return "image";
  if (AUDIO_EXT.includes(ext)) return "audio";
  if (VIDEO_EXT.includes(ext)) return "video";
  return null;
}

/** Segundos → "mm:ss" ou "h:mm:ss". */
export function formatDuration(total: number): string {
  if (!Number.isFinite(total) || total < 0) return "00:00";
  const s = Math.round(total);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = String(m).padStart(2, "0");
  const ss = String(sec).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** "mm:ss", "hh:mm:ss" ou segundos → segundos. Inválido → null. */
export function parseTime(text: string): number | null {
  const parts = text.trim().replace(",", ".").split(":");
  if (parts.length === 0 || parts.length > 3) return null;
  let total = 0;
  for (const part of parts) {
    if (!/^\d+(\.\d+)?$/.test(part)) return null;
    total = total * 60 + Number(part);
  }
  return total;
}

const numero = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${numero.format(bytes / 1024)} KB`;
  return `${numero.format(bytes / (1024 * 1024))} MB`;
}
