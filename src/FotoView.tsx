import { useCallback, useEffect, useState } from "react";
import {
  convertImage,
  formatBytes,
  pickSavePath,
  inspectImage,
  pickImage,
  type ConvertResult,
  type ImageFormat,
  type ImageInfo,
} from "./api";
import { IconCheck, IconFolder, IconImage } from "./icons";
import { PresetBar } from "./PresetBar";

export type Incoming = { path: string; nonce: number };

const OUTPUTS: { id: ImageFormat; label: string; note: string }[] = [
  { id: "jpg", label: "JPG", note: "Fotos, arquivo menor" },
  { id: "png", label: "PNG", note: "Mantém a transparência" },
  { id: "webp", label: "WEBP", note: "Para web" },
];

/** Formato sugerido: o primeiro diferente do original. */
function defaultTarget(source: string): ImageFormat {
  return source === "jpg" ? "png" : "jpg";
}

export function FotoView({
  incoming,
  dragging,
}: {
  incoming?: Incoming;
  dragging: boolean;
}) {
  const [image, setImage] = useState<ImageInfo | null>(null);
  const [target, setTarget] = useState<ImageFormat>("jpg");
  const [result, setResult] = useState<ConvertResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const showImage = useCallback((next: ImageInfo) => {
    setImage(next);
    setTarget(defaultTarget(next.format.toLowerCase()));
    setResult(null);
    setError(null);
  }, []);

  const openPath = useCallback(
    async (path: string) => {
      setError(null);
      try {
        showImage(await inspectImage(path));
      } catch (e) {
        setError(String(e));
      }
    },
    [showImage],
  );

  useEffect(() => {
    if (incoming) void openPath(incoming.path);
  }, [incoming, openPath]);

  const pick = useCallback(async () => {
    setError(null);
    try {
      const next = await pickImage();
      if (next) showImage(next);
    } catch (e) {
      setError(String(e));
    }
  }, [showImage]);

  const convert = useCallback(async () => {
    if (!image || busy) return;
    const stem = image.name.replace(/\.[^.]+$/, "");
    const suggested = `${stem}.${target}`;
    let output: string | null = null;
    try {
      output = await pickSavePath(suggested, "image");
    } catch (e) {
      setError(String(e));
      return;
    }
    if (!output) return; // usuário cancelou
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      setResult(await convertImage(image.path, target, output));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [image, target, busy]);

  const targetLabel = OUTPUTS.find((f) => f.id === target)?.label ?? "";

  return (
    <section className={image ? "work loaded" : "work empty"} aria-label="Foto">
      {image ? (
        <>
          <div className="preview">
            <img src={image.preview} alt={`Prévia de ${image.name}`} />
          </div>
          <aside className="panel">
            <p className="file-name" title={image.path}>
              {image.name}
            </p>
            <dl className="facts">
              <div>
                <dt>Dimensões</dt>
                <dd>
                  {image.width} × {image.height}
                </dd>
              </div>
              <div>
                <dt>Tamanho</dt>
                <dd>{formatBytes(image.size)}</dd>
              </div>
              <div>
                <dt>Formato</dt>
                <dd>{image.format}</dd>
              </div>
            </dl>

            <div className="convert">
              <p className="label">Converter para</p>
              <div className="formats" role="radiogroup" aria-label="Formato de saída">
                {OUTPUTS.map((f) => (
                  <button
                    key={f.id}
                    role="radio"
                    aria-checked={f.id === target}
                    className={f.id === target ? "format selected" : "format"}
                    onClick={() => {
                      setTarget(f.id);
                      setResult(null);
                    }}
                  >
                    <span className="radio" aria-hidden="true" />
                    <span className="format-name">{f.label}</span>
                    <span className="format-note">{f.note}</span>
                  </button>
                ))}
              </div>
              <button className="btn primary wide" onClick={convert} disabled={busy}>
                {busy ? "Convertendo…" : `Converter para ${targetLabel}`}
              </button>
            </div>

            <PresetBar
              kind="image"
              target={target}
              onApply={(t) => {
                const next = OUTPUTS.find((f) => f.id === t);
                if (next) {
                  setTarget(next.id);
                  setResult(null);
                }
              }}
            />

            {result && (
              <p className="result" role="status" title={result.path}>
                <IconCheck size={16} />
                <span>
                  Salvo como {result.name} · {formatBytes(result.size)}
                </span>
              </p>
            )}
            {error && (
              <p className="error" role="alert">
                {error}
              </p>
            )}
            <div className="panel-foot">
              <button className="btn quiet" onClick={pick} disabled={busy}>
                Abrir outra imagem
              </button>
            </div>
          </aside>
        </>
      ) : (
        <div className="drop-empty">
          <IconImage size={28} />
          <p className="empty-title">Arraste uma imagem aqui</p>
          <p className="empty-sub">JPG, PNG ou WEBP</p>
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
