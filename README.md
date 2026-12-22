# KitMidia

Conversor e editor de mídia para Windows — **Tauri 2 + Rust + React**.

A versão 0.3.0 é a reescrita do KitMidia (antes em C#/WPF) para Rust: app menor, instalador NSIS, bandeja, fila de trabalhos e atualização automática.

## Funcionalidades

### Foto
- Converte entre **JPG**, **PNG** e **WEBP**
- Prévia, dimensões e tamanho do arquivo
- Arraste & solte, botão de escolher arquivo ou "Abrir com" no Explorador

### Áudio
- Converte entre **MP3** (192 kbps), **WAV** (PCM 16 bits), **FLAC**, **OGG** (Vorbis), **M4A** (AAC 192 kbps) e **OPUS** (128 kbps)
- Aceita MP3, WAV, FLAC, OGG, M4A, AAC, WMA e OPUS
- **Converter em lote**: vários arquivos de uma vez vão para a aba Fila

### Vídeo
- Converte para **MP4**, **MKV**, **MOV**, **AVI** (H.264 + AAC) e **WEBM** (VP9 + Opus)
- **Extrair áudio (MP3)**, **Remover áudio** e **Extrair frame** em um tempo escolhido
- Prévia do quadro do vídeo
- **Converter em lote**

### Transcrição
- **Transcrever para texto** em Áudio e Vídeo: gera `.txt` e `.srt` (legendas) com o `whisper-cli` (whisper.cpp), tudo local
- O programa e o modelo multilíngue `ggml-base.bin` (~148 MB) são baixados no primeiro uso para `%LOCALAPPDATA%\KitMidia`
- Roda na fila, com progresso e cancelar

### Cortes
- Corte de **áudio** e **vídeo** por tempo (`mm:ss` ou `h:mm:ss`), com cópia direta (sem reencode)
- **Cortar em lote**: aplica o mesmo corte em vários arquivos
- Saída ao lado do original, com sufixo de corte no nome

### Fila
- Histórico da sessão: na fila, rodando (barra e %), feito, falhou ou cancelado
- Até 2 trabalhos ao mesmo tempo
- **Cancelar** em cada trabalho e **Abrir pasta** no resultado pronto

### Presets
- Salva o formato escolhido com um nome (por tipo: imagem, áudio ou vídeo) e aplica em um toque
- Presets guardados em `presets.json` na pasta de dados do app

### Bandeja e atualização
- **Instância única:** abrir o app de novo com ele na bandeja mostra a janela que já está aberta (e abre o arquivo passado por argumento)
- **Fechar a janela esconde para a bandeja**; o app só sai pelo menu **Fechar o app por completo**
- **Duplo clique** no ícone abre a janela
- Menu da bandeja (botão direito): **Configurações** (abre a janela), **Verificar atualização** e **Fechar o app por completo**
- **Atualização automática** pelo GitHub Releases: consulta sozinha ao abrir o app, baixa o `KitMidia.exe`, confere o SHA-256, troca o arquivo e reinicia

### Instalador (NSIS)
- Instalação para todos os usuários (`perMachine`)
- Registra **Converter com KitMidia** no menu de contexto do Explorador para JPG, PNG, WEBP, MP3, WAV, FLAC, OGG, M4A, OPUS, MP4, MKV, AVI, MOV e WEBM
- Liga o **iniciar com o Windows** (tarefa agendada elevada); a desinstalação desfaz isso e o menu de contexto
- WebView2 embutido (bootstrapper)

## Download

Baixe em **[Releases](https://github.com/paulo9z2/kit_midia/releases/latest)**:

- `KitMidia_0.3.0_x64-setup.exe` — instalador (recomendado)
- `KitMidia.exe` — executável avulso
- Arquivos `.sha256` para conferir a integridade

## Requisitos

- Windows 10 ou 11, 64 bits
- WebView2 (o instalador já cuida disso)
- **FFmpeg e FFprobe**: se não estiverem no `PATH` nem na pasta `bin\` ao lado do `KitMidia.exe`, o app baixa o pacote oficial no **primeiro uso** e extrai os dois para `%LOCALAPPDATA%\KitMidia\bin`. A barra de status mostra o progresso e depois "FFmpeg pronto" (ou "FFmpeg ausente" se o download falhar).

## Uso

1. Rode o instalador ou o `KitMidia.exe`.
2. Arraste um arquivo para a janela, clique em **Escolher arquivo** ou use **Abrir com** no Explorador.
3. Escolha o formato ou a ação e confirme. Na conversão individual, o diálogo **Salvar como** deixa escolher o nome e a pasta. No **lote**, os arquivos de saída ficam na mesma pasta do original.

## Desenvolvimento

Requisitos: Node.js, Rust (1.81+) e as ferramentas do Tauri para Windows.

```bat
npm install
npm run app:dev      rem roda em modo desenvolvimento (Vite + Tauri)
npm run build        rem só o frontend (TypeScript + Vite)
npm run app:build    rem gera release + instalador NSIS
deploy.bat           rem build release + copia para dist-deploy\ com SHA-256
deploy.bat release   rem o mesmo + publica a release no GitHub pela API (token em GH_TOKEN ou credencial do git)
```

Testes do backend:

```bat
cd src-tauri
cargo test --lib
```

## Estrutura

```
├── src/                        # Interface (React + TypeScript)
│   ├── App.tsx                 # abas, arraste & solte, barra de status
│   ├── FotoView.tsx            # aba Foto
│   ├── MediaView.tsx           # abas Áudio, Vídeo e Cortes
│   ├── FilaView.tsx            # aba Fila
│   ├── PresetBar.tsx           # presets salvos
│   ├── api.ts                  # tipos e chamadas ao backend (invoke/listen)
│   └── styles.css
├── src-tauri/                  # Backend (Rust + Tauri 2)
│   ├── src/lib.rs              # comandos Tauri e registro do app
│   ├── src/ffmpeg.rs           # localizar FFmpeg, probe, conversões, corte, frame
│   ├── src/image_ops.rs        # inspecionar e converter imagens
│   ├── src/jobs.rs             # fila de trabalhos, progresso e cancelar
│   ├── src/presets.rs          # presets em presets.json
│   ├── src/tray.rs             # ícone e menu da bandeja
│   ├── src/update.rs           # auto-update via GitHub Releases (consulta ao abrir)
│   ├── src/whisper.rs          # transcrição local (whisper-cli + modelo no 1º uso)
│   ├── src/startup.rs          # iniciar com o Windows
│   ├── windows/hooks.nsh       # ganchos do instalador NSIS
│   ├── capabilities/           # permissões do Tauri
│   └── icons/
├── deploy.bat                  # build + SHA-256 + release opcional
├── tools/publish-release.mjs   # publica a release pela API do GitHub
└── package.json
```

## Release e atualização

O auto-update lê a última release de `paulo9z2/kit_midia` e procura os arquivos `KitMidia.exe` e `KitMidia.exe.sha256`. Para publicar uma versão nova:

1. Atualize `version` em `src-tauri/tauri.conf.json` e `src-tauri/Cargo.toml`.
2. Ajuste `version` também em `package.json` e rode `deploy.bat release`. O script `tools/publish-release.mjs` publica pela API do GitHub usando `GH_TOKEN`/`GITHUB_TOKEN` ou a credencial do git para github.com (não precisa de `gh`).

O `.exe` não vai para o repositório (veja `.gitignore`); fica só na release.

## Licença

MIT
