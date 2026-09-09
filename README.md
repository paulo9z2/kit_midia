# kit midia

Conversor e extrator de mídia para Windows — WPF (.NET 10) com visual escuro estilo WinUI3, cantos arredondados e interface minimalista em dois painéis (Foto e Vídeo).

## Funcionalidades

### 🖼️ Foto
- Converte entre **JPG**, **PNG** e **WEBP** (via SixLabors.ImageSharp)
- Arraste & solte ou clique na área de upload

### 🎬 Vídeo (via FFmpeg bundled)
- **Extrair apenas o Áudio** → MP3 (192 kbps)
- **Deixar Vídeo sem Áudio** (mudo)
- **Mudar Formato do Vídeo** → MP4 / MKV / AVI / MOV / WEBM
- Prévia do frame do vídeo gerada automaticamente ao selecionar

## Requisitos

- Windows 11 (cantos arredondados nativos) / Windows 10
- [.NET 10 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/10.0)
- FFmpeg/FFprobe — o app usa os bundled em `runtime/`, ou o do PATH como fallback

## Uso

1. Baixe o release mais recente (`kit-midia-<versao>-win-x64.zip` em **Releases**)
2. Extraia e rode `KitMidia.exe`
3. Arraste uma foto/vídeo e escolha a operação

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
├── MainWindow.xaml / .cs      # interface de dois painéis
├── Services/MediaService.cs   # núcleo de conversão (ImageSharp + FFmpeg)
├── NativeMethods.cs           # P/Invoke para cantos arredondados (DWM)
├── KitMidia.csproj            # projeto WPF .NET 10
├── runtime/                   # ffmpeg/ffprobe (gitignored)
└── deploy.bat                 # publica + cria release (gitignored)
```

## Licença

MIT