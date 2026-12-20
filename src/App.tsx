import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { appInfo, initialFile, mediaTypeOf, updateRun, type AppInfo } from "./api";
import { FilaView } from "./FilaView";
import { FotoView, type Incoming } from "./FotoView";
import { MediaView } from "./MediaView";
import { IconFilm, IconImage, IconList, IconMusic, IconScissors } from "./icons";

type Tab = "foto" | "audio" | "video" | "cortes" | "fila";

const TABS: { id: Tab; label: string }[] = [
  { id: "foto", label: "Foto" },
  { id: "audio", label: "Áudio" },
  { id: "video", label: "Vídeo" },
  { id: "cortes", label: "Cortes" },
  { id: "fila", label: "Fila" },
];

function TabIcon({ id }: { id: Tab }) {
  if (id === "foto") return <IconImage size={16} />;
  if (id === "audio") return <IconMusic size={16} />;
  if (id === "video") return <IconFilm size={16} />;
  if (id === "cortes") return <IconScissors size={16} />;
  return <IconList size={16} />;
}

export default function App() {
  const [tab, setTab] = useState<Tab>("foto");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [dragging, setDragging] = useState(false);
  const [incoming, setIncoming] = useState<Partial<Record<Tab, Incoming>>>({});
  const tabRef = useRef<Tab>("foto");
  const nonceRef = useRef(0);

  useEffect(() => {
    tabRef.current = tab;
  }, [tab]);

  useEffect(() => {
    appInfo().then(setInfo).catch(() => setInfo(null));
  }, []);

  // Escolhe a aba pelo tipo do arquivo; na aba Cortes, áudio e vídeo ficam nela.
  const route = useCallback((path: string) => {
    const type = mediaTypeOf(path);
    const current = tabRef.current;
    let target: Tab;
    if (type === "image") target = "foto";
    else if (type === "audio") target = current === "cortes" ? "cortes" : "audio";
    else if (type === "video") target = current === "cortes" ? "cortes" : "video";
    else target = current;
    const nonce = ++nonceRef.current;
    setTab(target);
    setIncoming((prev) => ({ ...prev, [target]: { path, nonce } }));
  }, []);

  // Arquivo aberto pelo menu de contexto do Explorer (argumento da linha de comando).
  useEffect(() => {
    initialFile()
      .then((path) => {
        if (path) route(path);
      })
      .catch(() => undefined);
  }, [route]);

  // Drag & drop da janela: o Tauri entrega os caminhos dos arquivos soltos.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "drop") {
          setDragging(false);
          const first = payload.paths[0];
          if (first) route(first);
        } else if (payload.type === "leave") {
          setDragging(false);
        } else {
          setDragging(true);
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => setDragging(false));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [route]);

  return (
    <div className="app">
      <header className="topbar">
        <span className="brand">KitMidia</span>
        <nav className="tabs" role="tablist" aria-label="Tipo de mídia">
          {TABS.map((t) => (
            <button
              key={t.id}
              role="tab"
              aria-selected={t.id === tab}
              className={t.id === tab ? "tab active" : "tab"}
              onClick={() => setTab(t.id)}
            >
              <TabIcon id={t.id} />
              <span>{t.label}</span>
            </button>
          ))}
        </nav>
      </header>

      <main className="stage">
        <div className="pane" hidden={tab !== "foto"}>
          <FotoView incoming={incoming.foto} dragging={tab === "foto" && dragging} />
        </div>
        <div className="pane" hidden={tab !== "audio"}>
          <MediaView
            mode="audio"
            incoming={incoming.audio}
            dragging={tab === "audio" && dragging}
            onQueued={() => setTab("fila")}
          />
        </div>
        <div className="pane" hidden={tab !== "video"}>
          <MediaView
            mode="video"
            incoming={incoming.video}
            dragging={tab === "video" && dragging}
            onQueued={() => setTab("fila")}
          />
        </div>
        <div className="pane" hidden={tab !== "cortes"}>
          <MediaView
            mode="cortes"
            incoming={incoming.cortes}
            dragging={tab === "cortes" && dragging}
            onQueued={() => setTab("fila")}
          />
        </div>
        <div className="pane" hidden={tab !== "fila"}>
          <FilaView />
        </div>
      </main>

      <footer className="statusbar">
        <span>KitMidia {info ? `v${info.version}` : ""}</span>
        <span className="status-right">
          <button className="linkbtn" onClick={() => void updateRun()}>
            Verificar atualização
          </button>
          <span className="ffmpeg">
            <span className={info?.ffmpeg ? "dot ok" : "dot"} aria-hidden="true" />
            {info ? (info.ffmpeg ? "FFmpeg pronto" : "FFmpeg ausente") : "—"}
          </span>
        </span>
      </footer>
    </div>
  );
}
