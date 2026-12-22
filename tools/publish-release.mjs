// Publica a release do KitMidia no GitHub pela API REST (sem GitHub CLI).
// Token: GH_TOKEN / GITHUB_TOKEN, ou a credencial do git para github.com.
// Uso: node tools/publish-release.mjs

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "paulo9z2/kit_midia";
const root = dirname(dirname(fileURLToPath(import.meta.url)));
const dist = join(root, "dist-deploy");

function getToken() {
  if (process.env.GH_TOKEN) return process.env.GH_TOKEN.trim();
  if (process.env.GITHUB_TOKEN) return process.env.GITHUB_TOKEN.trim();
  try {
    const out = execFileSync("git", ["credential", "fill"], {
      cwd: root,
      input: "protocol=https\nhost=github.com\n\n",
      encoding: "utf8",
    });
    const m = out.match(/^password=(.+)$/m);
    if (m) return m[1].trim();
  } catch {
    // cai no erro abaixo
  }
  throw new Error("Sem token do GitHub: defina GH_TOKEN ou autentique o git para github.com.");
}

const token = getToken();

async function api(path, options = {}) {
  const res = await fetch(`https://api.github.com${path}`, {
    ...options,
    headers: {
      Authorization: `Bearer ${token}`,
      Accept: "application/vnd.github+json",
      "User-Agent": "KitMidia",
      ...(options.headers ?? {}),
    },
  });
  const text = await res.text();
  if (!res.ok) throw new Error(`${options.method ?? "GET"} ${path}: ${res.status} ${text}`);
  return text ? JSON.parse(text) : null;
}

async function upload(url, file) {
  const data = readFileSync(file);
  const res = await fetch(url, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${token}`,
      Accept: "application/vnd.github+json",
      "Content-Type": "application/octet-stream",
      "User-Agent": "KitMidia",
    },
    body: data,
  });
  const text = await res.text();
  if (!res.ok) throw new Error(`upload ${basename(file)}: ${res.status} ${text}`);
  return JSON.parse(text);
}

const version = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8")).version;
const tag = `v${version}`;

if (!existsSync(join(dist, "KitMidia.exe"))) {
  throw new Error("dist-deploy\\KitMidia.exe não encontrado; rode o build antes.");
}
const files = readdirSync(dist).filter(
  (f) =>
    f === "KitMidia.exe" ||
    f === "KitMidia.exe.sha256" ||
    f === `KitMidia_${version}_x64-setup.exe` ||
    f === `KitMidia_${version}_x64-setup.exe.sha256`,
);

const existing = await fetch(`https://api.github.com/repos/${REPO}/releases/tags/${tag}`, {
  headers: { Authorization: `Bearer ${token}`, Accept: "application/vnd.github+json", "User-Agent": "KitMidia" },
});
if (existing.ok) {
  throw new Error(`A release ${tag} já existe. Aumente a versão antes de publicar de novo.`);
}

console.log(`Publicando a release ${tag} em ${REPO}...`);
const release = await api(`/repos/${REPO}/releases`, {
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({
    tag_name: tag,
    name: `KitMidia ${tag}`,
    body: `KitMidia ${tag} (Tauri 2 + Rust). Instalador NSIS: KitMidia_${version}_x64-setup.exe`,
    draft: false,
    prerelease: false,
  }),
});

for (const name of files) {
  const asset = await upload(
    `https://uploads.github.com/repos/${REPO}/releases/${release.id}/assets?name=${encodeURIComponent(name)}`,
    join(dist, name),
  );
  console.log(`  enviado: ${asset.name} (${asset.size} bytes)`);
}

console.log(`Release ${tag} publicada: ${release.html_url}`);
