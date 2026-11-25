using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using SixLabors.ImageSharp;
using SixLabors.ImageSharp.Formats.Jpeg;
using SixLabors.ImageSharp.Formats.Png;
using SixLabors.ImageSharp.Formats.Webp;

namespace KitMidia.Services;

/// <summary>
/// Núcleo de mídia do Kit Midia.
/// - Imagens: conversão nativa via SixLabors.ImageSharp (JPG/PNG/WebP), sem dependência externa.
/// - Vídeo/áudio: FFmpeg (bundled em runtime/ffmpeg.exe) para extrair áudio, mutar e converter.
/// Tudo roda em Task, expondo progresso via IProgress&lt;string&gt;.
/// </summary>
public class MediaService
{
    private static readonly string AppDir = AppDomain.CurrentDomain.BaseDirectory;

    /// <summary>Localiza o ffmpeg (prioriza o bundled, senão o do PATH).</summary>
    public static string? FfmpegPath { get; } = ResolveFfmpeg();

    private static string? ResolveFfmpeg()
    {
        var bundled = Path.Combine(AppDir, "runtime", "ffmpeg.exe");
        if (File.Exists(bundled)) return bundled;
        try
        {
            var psi = new ProcessStartInfo("where", "ffmpeg")
            {
                RedirectStandardOutput = true, UseShellExecute = false,
                CreateNoWindow = true, WindowStyle = ProcessWindowStyle.Hidden,
            };
            using var p = Process.Start(psi);
            if (p is null) return null;
            var line = p.StandardOutput.ReadLine();
            p.WaitForExit(5000);
            return !string.IsNullOrWhiteSpace(line) && File.Exists(line) ? line : null;
        }
        catch { return null; }
    }

    // ────────────────────────── IMAGEM ──────────────────────────

    public enum ImageFormat { Jpg, Png, Webp }

    public static bool IsImage(string path) =>
        Path.GetExtension(path).ToLowerInvariant() is ".jpg" or ".jpeg" or ".png" or ".webp" or ".bmp" or ".gif" or ".tiff";

    public static string FormatToExt(ImageFormat f) => f switch
    {
        ImageFormat.Jpg => ".jpg",
        ImageFormat.Png => ".png",
        ImageFormat.Webp => ".webp",
        _ => ".bin",
    };

    public virtual string ConvertImage(string input, ImageFormat target, IProgress<string>? progress = null)
    {
        var inputExt = Path.GetExtension(input).ToLowerInvariant();

        // Se já estiver no formato destino, não precisa reencodar.
        var map = MapExtToFormat(inputExt);
        if (map.HasValue && map.Value == target) return input;

        var outPath = Path.Combine(
            Path.GetDirectoryName(input)!,
            Path.GetFileNameWithoutExtension(input) + FormatToExt(target));

        using (var image = Image.Load(input))
        {
            // Remove metadados sensíveis + garante branch Encoding.Default sem BackgroundWorker. Cor perfil já gerenciado.
            image.Metadata.ExifProfile = null;
            image.Metadata.IccProfile = null;

            switch (target)
            {
                case ImageFormat.Jpg:
                    image.Save(outPath, new JpegEncoder { Quality = 92 });
                    break;
                case ImageFormat.Png:
                    image.Save(outPath, new PngEncoder { CompressionLevel = PngCompressionLevel.BestCompression });
                    break;
                case ImageFormat.Webp:
                    image.Save(outPath, new WebpEncoder { Quality = 90, FileFormat = WebpFileFormatType.Lossy });
                    break;
                default:
                    throw new NotSupportedException("Formato de imagem não suportado.");
            }
        }

        progress?.Report($"Imagem convertida: {Path.GetFileName(outPath)}");
        return outPath;
    }

    private static ImageFormat? MapExtToFormat(string ext) => ext switch
    {
        ".jpg" or ".jpeg" => ImageFormat.Jpg,
        ".png" => ImageFormat.Png,
        ".webp" => ImageFormat.Webp,
        _ => null,
    };

    /// <summary>Extrai um frame do vídeo como PNG thumbnail para prévia na UI.</summary>
    public virtual string ExtractVideoThumbnail(string input, string? tempDir = null)
    {
        if (FfmpegPath is null)
            throw new InvalidOperationException("FFmpeg não encontrado para gerar a prévia do vídeo.");

        tempDir ??= System.IO.Path.GetTempPath();
                var thumb = System.IO.Path.Combine(tempDir,
                    $"{System.IO.Path.GetFileNameWithoutExtension(input)}_thumb_{Environment.TickCount64}.png");
                // -ss 1 busca instantânea no 1º segundo (não varre o vídeo todo); -frames:v 1 = 1 frame só.
                // -hide_banner -loglevel error: não redirecionamos canais, senão o stderr enche o pipe e trava.
                var args = $"-hide_banner -loglevel error -ss 1 -i \"{input}\" -frames:v 1 -vf \"scale=400:-1\" -y \"{thumb}\"";

                var psi = new ProcessStartInfo
                {
                    FileName = FfmpegPath,
                    Arguments = args,
                    UseShellExecute = false,
                    CreateNoWindow = true,
                    WindowStyle = ProcessWindowStyle.Hidden,
                };
        using var proc = Process.Start(psi);
        if (proc is null) throw new InvalidOperationException("Não foi possível iniciar o FFmpeg para a prévia.");
        proc.WaitForExit(15000);

        return File.Exists(thumb) ? thumb : string.Empty;
    }

    // ────────────────────────── VÍDEO / ÁUDIO ──────────────────────────

    /// <summary>Extrai apenas o áudio do vídeo (para MP3 192k).</summary>
    public virtual Task<string> ExtractAudioAsync(string input, IProgress<string>? progress = null, CancellationToken ct = default)
        => RunFfmpegAsync(input, BuildAudioArgs(input, mp3: true), "Extraindo áudio", progress, ct);

    /// <summary>Deixa o vídeo sem áudio (mudo, copia vídeo sem reencodar).</summary>
    public virtual Task<string> MuteVideoAsync(string input, IProgress<string>? progress = null, CancellationToken ct = default)
        => RunFfmpegAsync(input, BuildMuteArgs(input), "Removendo áudio", progress, ct);

    /// <summary>Converte o vídeo para o formato de container escolhido (reencoda vídeo; copia áudio).</summary>
    public virtual Task<string> ConvertVideoAsync(string input, string targetExt, IProgress<string>? progress = null, CancellationToken ct = default)
        => RunFfmpegAsync(input, BuildConvertArgs(input, targetExt), "Convertendo vídeo", progress, ct);

    public static bool IsVideo(string path) =>
        Path.GetExtension(path).ToLowerInvariant() is ".mp4" or ".mkv" or ".avi" or ".mov" or ".webm" or ".flv" or ".m4v";

    public static bool IsAudio(string path) =>
        Path.GetExtension(path).ToLowerInvariant() is
        ".mp3" or ".wav" or ".flac" or ".ogg" or ".oga" or ".m4a" or ".aac" or ".wma" or ".opus" or ".aiff";

    /// <summary>Converte um áudio para outro container/códec (FFmpeg). Mesmos formatos de saída da aba Áudio.</summary>
    public virtual Task<string> ConvertAudioAsync(string input, string targetExt,
        IProgress<string>? progress = null, CancellationToken ct = default)
    {
        targetExt = targetExt.ToLowerInvariant().TrimStart('.');
        var ext = "." + targetExt;
        if (Path.GetExtension(input).ToLowerInvariant() == ext)
            return Task.FromResult(input);
        return RunFfmpegAsync(input, BuildAudioConvertArgs(input, ext), "Convertendo áudio", progress, ct);
    }

    private static string BuildAudioConvertArgs(string input, string ext)
    {
        var outName = Path.Combine(Path.GetDirectoryName(input)!,
            Path.GetFileNameWithoutExtension(input) + ext);
        string codecs = ext switch
        {
            ".mp3" => "-c:a libmp3lame -b:a 192k",
            ".wav" => "-c:a pcm_s16le",
            ".flac" => "-c:a flac",
            ".ogg" => "-c:a libvorbis -q:a 6",
            ".m4a" => "-c:a aac -b:a 192k",
            ".opus" => "-c:a libopus -b:a 128k",
            ".aac" => "-c:a aac -b:a 192k",
            _ => throw new NotSupportedException($"Formato de áudio não suportado: {ext}"),
        };
        return BuildArg(input, outName, $"-vn {codecs}");
    }

    /// <summary>Recorta um trecho (stream copy — sem reencode, rápido e sem perda).
    /// endSeconds = 0 → até o fim do arquivo.</summary>
    public virtual Task<string> TrimMediaAsync(string input, double startSeconds, double endSeconds,
        IProgress<string>? progress = null, CancellationToken ct = default)
    {
        var outName = Path.Combine(Path.GetDirectoryName(input)!,
            Path.GetFileNameWithoutExtension(input) + "_corte" + Path.GetExtension(input));
        // -ss ANTES de -i = seek rápido; -t = duração a manter (end-start); -c copy = sem reencode.
        var durPart = endSeconds > startSeconds ? $" -t {endSeconds - startSeconds:0.00}" : "";
        return RunFfmpegAsync(input,
            $"-ss {startSeconds:0.00}{durPart} -i \"{input}\" -c copy -y \"{outName}\"",
            "Recortando", progress, ct);
    }

    private async Task<string> RunFfmpegAsync(string input, string args, string label,
        IProgress<string>? progress, CancellationToken ct)
    {
        if (FfmpegPath is null)
            throw new InvalidOperationException(
                "FFmpeg não encontrado. O arquivo runtime/ffmpeg.exe deve estar junto do aplicativo.");

        var psi = new ProcessStartInfo
        {
            FileName = FfmpegPath,
            Arguments = args,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            WindowStyle = ProcessWindowStyle.Hidden,
        };

        using var proc = new Process { StartInfo = psi, EnableRaisingEvents = true };
        proc.Start();

        ct.ThrowIfCancellationRequested();

        // Progresso por linha do stderr do ffmpeg (time=00:00:0x).
        _ = Task.Run(async () =>
        {
            while (true)
            {
                var line = await proc.StandardError.ReadLineAsync().ConfigureAwait(false);
                if (line is null) break;
                var i = line.IndexOf("time=", StringComparison.Ordinal);
                if (i >= 0 && progress is not null)
                {
                    var time = line[(i + 5)..].Split(' ')[0];
                    progress.Report($"{label}… {time}");
                }
            }
        }, ct);

        await proc.WaitForExitAsync(ct).ConfigureAwait(false);

        // Descobre o arquivo de saída (o mais novo do glob do nome de entrada + "*" — inclui sufixos como _corte).
        var dir = Path.GetDirectoryName(input)!;
        var baseName = Path.GetFileNameWithoutExtension(input);
        var newest = Directory.EnumerateFiles(dir, baseName + ".*")
            .Concat(Directory.EnumerateFiles(dir, baseName + "_*"))
            .Where(f => !string.Equals(f, input, StringComparison.OrdinalIgnoreCase))
            .OrderByDescending(File.GetLastWriteTimeUtc)
            .FirstOrDefault();

        if (proc.ExitCode != 0 || newest is null)
            throw new InvalidOperationException($"Falha no FFmpeg (código {proc.ExitCode}). Arquivo de origem pode estar corrompido ou o FFmpeg não processou o arquivo.");

        progress?.Report($"{label} concluído: {Path.GetFileName(newest)}");
        return newest;
    }

    // ─────────── arg builders ───────────

    private static string BuildAudioArgs(string input, bool mp3)
    {
        var outName = Path.Combine(
            Path.GetDirectoryName(input)!,
            Path.GetFileNameWithoutExtension(input) + ".mp3");
        return BuildArg(input, outName,
            $"-vn -acodec libmp3lame -ab 192k -y");
    }

    private static string BuildMuteArgs(string input)
    {
        var outName = Path.Combine(
            Path.GetDirectoryName(input)!,
            Path.GetFileNameWithoutExtension(input) + "_mudo.mp4");
        return BuildArg(input, outName, "-an -y");
    }

    private static string BuildConvertArgs(string input, string targetExt)
    {
        var outName = Path.Combine(
            Path.GetDirectoryName(input)!,
            Path.GetFileNameWithoutExtension(input) + targetExt);
        return BuildArg(input, outName, "-c:v libx264 -crf 20 -c:a aac -b:a 128k -y");
    }

    private static string BuildArg(string input, string output, string codecArgs)
    {
        return $"-i \"{input}\" {codecArgs} \"{output}\"";
    }
}