// KitMidia.Deploy — tooling de release 100% C# (espelho do Translucid.Deploy).
//
//   dotnet run --project deploy -- <versao>          # build + zip + sha256
//   dotnet run --project deploy -- <versao> --release # acima + GitHub release + tag
//
// O .exe e o FFmpeg vão APENAS para o zip do Release — nunca para o repositório.
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;

if (args.Length == 0 || !Version.TryParse(args[0], out var version))
{
    Console.WriteLine("Uso: dotnet run --project deploy -- <versao> [--release]");
    return 1;
}

var makeRelease = args.Contains("--release", StringComparer.OrdinalIgnoreCase);
var root = FindRoot();
var dist = Path.Combine(root, "dist", "KitMidia");
var publishDir = Path.Combine(root, "Publish");
Directory.CreateDirectory(publishDir);
var versionString = version.ToString(3); // 1.3 -> 1.3.0

// ------------------------------------------------------------------ build

Console.WriteLine($"[1/5] publish single-file v{versionString}...");
// Limpa bin/obj antes de publicar: o WPF "wpftmp" acumula AssemblyInfo duplicado
// quando há build anterior no mesmo obj/Release/.../win-x64.
foreach (var d in new[] { Path.Combine(root, "bin"), Path.Combine(root, "obj"), dist })
{
    TryDeleteDir(d);
}

var exit = Run("dotnet", new[] { "publish", "KitMidia.csproj",
    "-c", "Release",
    "-r", "win-x64",
    "--self-contained", "true",
    "-p:PublishSingleFile=true",
    "-p:IncludeNativeLibrariesForSelfExtract=true",
    "-p:IncludeAllContentForSelfExtract=true",
    "-p:GenerateTargetFrameworkAttribute=false",
    $"-p:Version={versionString}", "-o", dist });
if (exit != 0)
{
    Console.Error.WriteLine($"ERRO: dotnet publish saiu com código {exit}");
    return exit;
}

var exe = Path.Combine(dist, "KitMidia.exe");
if (!File.Exists(exe))
{
    Console.Error.WriteLine("ERRO: publish não gerou KitMidia.exe");
    return 1;
}

// ------------------------------------------------------------------- ffmpeg

Console.WriteLine("[2/5] copiando FFmpeg/FFprobe para o publish...");
var runtimeOut = Path.Combine(dist, "runtime");
Directory.CreateDirectory(runtimeOut);
foreach (var ff in new[] { "ffmpeg.exe", "ffprobe.exe" })
{
    var src = Path.Combine(root, "runtime", ff);
    if (File.Exists(src))
    {
        File.Copy(src, Path.Combine(runtimeOut, ff), overwrite: true);
    }
    else
    {
        Console.Error.WriteLine($"AVISO: runtime/{ff} não encontrado — o app precisará do FFmpeg no PATH.");
    }
}

// ------------------------------------------------------------------- zip

Console.WriteLine("[3/5] montando Publish/kit-midia-{version}.zip...");
var zipPath = Path.Combine(publishDir, $"kit-midia-{versionString}-win-x64.zip");
var zipFiles = new List<string> { exe };
foreach (var ff in new[] { "ffmpeg.exe", "ffprobe.exe" })
{
    var p = Path.Combine(runtimeOut, ff);
    if (File.Exists(p)) zipFiles.Add(p);
}
var readme = Path.Combine(root, "README.md");
if (File.Exists(readme)) zipFiles.Add(readme);

await using (var stream = File.Create(zipPath))
using (var zip = new ZipArchive(stream, ZipArchiveMode.Create))
{
    foreach (var file in zipFiles)
    {
        var entryName = Path.GetFileName(file);
        if (file.StartsWith(runtimeOut, StringComparison.OrdinalIgnoreCase))
        {
            entryName = Path.Combine("runtime", Path.GetFileName(file));
        }
        zip.CreateEntryFromFile(file, entryName, CompressionLevel.Optimal);
    }
}

Console.WriteLine("[4/5] SHA-256...");
await using var fs = File.OpenRead(zipPath);
var sha = Convert.ToHexString(await SHA256.Create().ComputeHashAsync(fs));
await using var shaFs = File.Create(zipPath + ".sha256");
await shaFs.WriteAsync(Encoding.ASCII.GetBytes($"{sha}  kit-midia-{versionString}-win-x64.zip\n"));

Console.WriteLine($"[5/5] pacote pronto: {new FileInfo(zipPath).Length:N0} bytes | sha256 {sha[..16]}…");

// --------------------------------------------------------------- release

if (!makeRelease)
{
    Console.WriteLine("===== Concluído (sem --release; pacote em Publish/) =====");
    return 0;
}

Console.WriteLine($"[gh] release v{versionString}...");
exit = Run("gh", new[]
{
    "release", "create", $"v{versionString}",
    "--repo", "paulo9z2/kit_midia",
    "--title", $"Kit Midia v{versionString}",
    "--generate-notes",
    zipPath, zipPath + ".sha256",
}, ignoreFailure: true);
if (exit != 0)
{
    // Release/tag já existem: recria por cima.
    Run("gh", new[] { "release", "delete", $"v{versionString}", "--repo", "paulo9z2/kit_midia", "--yes" }, ignoreFailure: true);
    exit = Run("gh", new[]
    {
        "release", "create", $"v{versionString}",
        "--repo", "paulo9z2/kit_midia",
        "--title", $"Kit Midia v{versionString}",
        "--generate-notes",
        zipPath, zipPath + ".sha256",
    });
    if (exit != 0)
    {
        Console.Error.WriteLine("ERRO ao criar release no GitHub.");
        return exit;
    }
}

Console.WriteLine("[git] commit + push + tag...");
Run("git", new[] { "add", "-A", "App.xaml", "App.xaml.cs", "MainWindow.xaml", "MainWindow.xaml.cs",
    "NativeMethods.cs", "KitMidia.csproj", "app.manifest", "README.md", ".gitignore",
    "Services" }, ignoreFailure: true);
Run("git", new[] { "commit", "-m", $"Deploy v{versionString}", "--allow-empty" }, ignoreFailure: true);
Run("git", new[] { "push", "origin", "main" }, ignoreFailure: true);
Run("git", new[] { "tag", "-f", $"v{versionString}" }, ignoreFailure: true);
Run("git", new[] { "push", "origin", $"v{versionString}", "--force" }, ignoreFailure: true);

Console.WriteLine($"===== v{versionString} publicada =====");
return 0;

// ----------------------------------------------------------------- utils

static int Run(string fileName, IReadOnlyList<string> arguments, bool ignoreFailure = false)
{
    var psi = new ProcessStartInfo(fileName)
    {
        WorkingDirectory = FindRoot(),
        CreateNoWindow = true,
        RedirectStandardError = true,
        RedirectStandardOutput = true,
        UseShellExecute = false,
    };
    foreach (var a in arguments)
    {
        psi.ArgumentList.Add(a); // quoting correto mesmo com espaços no caminho
    }

    using var p = Process.Start(psi) ?? throw new InvalidOperationException($"não iniciou: {fileName}");
    var output = p.StandardOutput.ReadToEnd();
    var err = p.StandardError.ReadToEnd();
    p.WaitForExit();
    if (output.Length > 0)
    {
        Console.Write(output);
    }
    if (p.ExitCode != 0 && !ignoreFailure)
    {
        Console.Error.WriteLine($"ERRO: {fileName} {arguments[0]} saiu com código {p.ExitCode}");
        if (!string.IsNullOrWhiteSpace(err))
        {
            Console.Error.WriteLine(err);
        }
    }
    return p.ExitCode;
}

static void TryDeleteDir(string path)
{
    try
    {
        if (Directory.Exists(path)) Directory.Delete(path, recursive: true);
    }
    catch { /* arquivos em uso podem impedir; o build de qualquer forma regenera */ }
}

static string FindRoot()
{
    // Sobe da pasta do executável/working dir até achar o KitMidia.csproj.
    foreach (var start in new[] { Environment.CurrentDirectory, AppContext.BaseDirectory })
    {
        var dir = new DirectoryInfo(start);
        while (dir is not null)
        {
            if (File.Exists(Path.Combine(dir.FullName, "KitMidia.csproj")))
            {
                return dir.FullName;
            }
            dir = dir.Parent!;
        }
    }
    throw new InvalidOperationException("Raiz do projeto não encontrada");
}