// Publica a release do KitMidia no GitHub pela API REST (sem GitHub CLI).
// Token: GH_TOKEN / GITHUB_TOKEN, ou a credencial do git para github.com.
// Uso: node tools/publish-release.mjs

import { execFileSync } from "node:child_process";
import dns from "node:dns";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// uploads.github.com falha por IPv6 em algumas redes; usa IPv4 primeiro.
dns.setDefaultResultOrder("ipv4first");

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
  let lastError;
  for (let attempt = 1; attempt <= 3; attempt++) {
    try {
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
    } catch (e) {
      lastError = e;
      if (attempt < 3) await new Promise((r) => setTimeout(r, 2000 * attempt));
    }
  }
  throw lastError;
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

let release;
if (existing.ok) {
  // Retoma uma release criada antes (por exemplo, se um upload falhou).
  release = await existing.json();
  console.log(`Release ${tag} já existe; completando os arquivos que faltam...`);
} else {
  console.log(`Publicando a release ${tag} em ${REPO}...`);
  release = await api(`/repos/${REPO}/releases`, {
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
}

for (const name of files) {
  const file = join(dist, name);
  const size = statSync(file).size;
  const current = (release.assets ?? []).find((a) => a.name === name);
  if (current && current.size === size) {
    console.log(`  já enviado: ${name} (${size} bytes)`);
    continue;
  }
  if (current) {
    await api(`/repos/${REPO}/releases/assets/${current.id}`, { method: "DELETE" });
  }
  const asset = await upload(
    `https://uploads.github.com/repos/${REPO}/releases/${release.id}/assets?name=${encodeURIComponent(name)}`,
    file,
  );
  console.log(`  enviado: ${asset.name} (${asset.size} bytes)`);
}

console.log(`Release ${tag} publicada: ${release.html_url}`);
