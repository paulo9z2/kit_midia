import { useCallback, useEffect, useState } from "react";
import { presetDelete, presetSave, presetsList, type Preset } from "./api";

/** Presets do tipo: aplicar em um toque, salvar o formato atual com nome, remover. */
export function PresetBar({
  kind,
  target,
  onApply,
}: {
  kind: "image" | "audio" | "video";
  target: string;
  onApply: (target: string) => void;
}) {
  const [presets, setPresets] = useState<Preset[]>([]);
  const [selected, setSelected] = useState("");
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      setPresets(await presetsList());
    } catch {
      setPresets([]);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const apply = (id: string) => {
    setSelected(id);
    const preset = presets.find((p) => p.id === id);
    if (preset) onApply(preset.target);
  };

  const save = async () => {
    setError(null);
    try {
      const preset = await presetSave(name, kind, target);
      setName("");
      setNaming(false);
      await reload();
      setSelected(preset.id);
    } catch (e) {
      setError(String(e));
    }
  };

  const remove = async () => {
    if (!selected) return;
    setError(null);
    try {
      await presetDelete(selected);
      setSelected("");
      await reload();
    } catch (e) {
      setError(String(e));
    }
  };

  const mine = presets.filter((p) => p.kind === kind);

  return (
    <div className="presets">
      <p className="label">Presets</p>
      <div className="preset-row">
        <select
          className="select"
          value={selected}
          onChange={(e) => apply(e.target.value)}
          aria-label="Presets salvos"
        >
          <option value="">Nenhum</option>
          {mine.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name} · {p.target.toUpperCase()}
            </option>
          ))}
        </select>
        <button className="btn secondary small" onClick={() => setNaming((v) => !v)}>
          Salvar
        </button>
        {selected && (
          <button className="btn quiet small" onClick={remove}>
            Remover
          </button>
        )}
      </div>
      {naming && (
        <div className="preset-row">
          <input
            className="preset-name"
            value={name}
            placeholder="Nome do preset"
            onChange={(e) => setName(e.target.value)}
            spellCheck={false}
          />
          <button className="btn primary small" onClick={save}>
            Salvar
          </button>
        </div>
      )}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
