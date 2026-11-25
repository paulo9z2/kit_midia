# kit midia

Conversor e extrator de mídia para Windows — WPF (.NET 10) com visual escuro estilo WinUI3, cantos arredondados e interface minimalista em 4 abas (**Foto**, **Áudio**, **Vídeo** e **Cortes**).

## Funcionalidades

### 🖼️ Foto
- Converte entre **JPG**, **PNG** e **WEBP** (via SixLabors.ImageSharp)
- Arraste & solte ou clique na área de upload

### 🎵 Áudio
- Converte entre **MP3**, **WAV**, **FLAC**, **OGG**, **M4A** e **OPUS** (via FFmpeg bundled)
- Aceita entrada em MP3, WAV, FLAC, OGG, M4A, AAC, WMA, OPUS, AIFF e áudio extraído de vídeo
- Escolher o chip de formato já inicia a conversão (mesmo fluxo da aba Foto)

### 🎬 Vídeo (via FFmpeg bundled)
- **Extrair apenas o Áudio** → MP3 (192 kbps)
- **Deixar Vídeo sem Áudio** (mudo)
- **Mudar Formato do Vídeo** → MP4 / MKV / AVI / MOV / WEBM
- Prévia do frame do vídeo gerada automaticamente ao selecionar

### ✂️ Cortes
- Recorte de **áudio** por intervalo `mm:ss` (ex.: `00:05` → `01:30`)
- Stream copy (sem reencode — rápido e sem perda de qualidade)
- Saída: `nome_original_corte.ext` na mesma pasta
- Corte de vídeo no roadmap (M3)

## Roadmap

- [x] **M1** — abas + conversão de áudio + corte de áudio
- [ ] **M2** — transcrição offline (Whisper.net): áudio/vídeo → TXT + SRT
- [ ] **M3** — polimento: batch/fila, recorte de vídeo, SRT com ajuste fino, modo GPU

## Requisitos

- Windows 11 (cantos arredondados nativos) / Windows 10
- [.NET 10 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/10.0)
- FFmpeg/FFprobe — o app usa os bundled em `runtime/`, ou o do PATH como fallback

## Uso

1. Baixe o release mais recente (`kit-midia-<versao>-win-x64.zip` em **Releases**)
2. Extraia e rode `KitMidia.exe`
3. Vá na aba desejada, arraste o arquivo e escolha a operação

## Instalação do FFmpeg (build)

O `runtime/ffmpeg.exe` + `runtime/ffprobe.exe` **não** estão no repositório (muito grandes). Copie-os para `runtime/` antes de rodar:

```bat
winget install -e --id Gyan.FFmpeg
```

e copie `ffmpeg.exe` + `ffprobe.exe` para `runtime/`.

## Deploy

O `.exe` **não** vai para o repositório — apenas para o **GitHub Releases**.

```bat
rem publica local (gera a pasta publish/)
deploy.bat 1.0.0

rem publica + cria GitHub Release
deploy.bat 1.0.0 --release
```

> O `deploy.bat` e a pasta `runtime/` são ignorados pelo git (`.gitignore`). Apenas o código-fonte sobe para o GitHub; o executável é distribuído via Releases.

## Estrutura

```
Desktop/kit_midia/
├── App.xaml / App.xaml.cs     # tema escuro + handlers globais
├── MainWindow.xaml / .cs      # interface em 4 abas (Foto/Áudio/Vídeo/Cortes)
├── Services/MediaService.cs   # núcleo: conversão + extração + corte (ImageSharp + FFmpeg)
├── NativeMethods.cs           # P/Invoke para cantos arredondados (DWM)
├── KitMidia.csproj            # projeto WPF .NET 10 (single-file publish)
├── runtime/                   # ffmpeg/ffprobe (gitignored)
└── deploy.bat                 # publica + cria release (gitignored)
```

## Licença

MIT
