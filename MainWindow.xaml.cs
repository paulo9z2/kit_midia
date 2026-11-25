using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using KitMidia.Services;

namespace KitMidia;

public partial class MainWindow : Window
{
    private readonly MediaService _media = new();

    private string? _photoPath;
    private string? _videoPath;
    private string? _audioPath;
    private string? _cutPath;
    private string _cutKind = ""; // "audio" | "video"
    private MediaService.ImageFormat? _selectedFormat;
    private bool _busy;

    private static readonly System.Windows.Media.Brush TabActiveBg =
        new System.Windows.Media.SolidColorBrush(Color.FromRgb(0x00, 0xD2, 0xFF));
    private static readonly System.Windows.Media.Brush TabInactiveBg =
        new System.Windows.Media.SolidColorBrush(Color.FromRgb(0x1D, 0x1D, 0x26));
    private static readonly System.Windows.Media.Brush TabActiveFg =
        new System.Windows.Media.SolidColorBrush(Color.FromRgb(0x00, 0x12, 0x1A));

    // cantos arredondados do DWM (estilo WinUI3) — reaplica ao maximizar
    private HwndSource? _hwndSource;

    public MainWindow()
    {
        InitializeComponent();
        ChipPng.IsChecked = true; // formato padrão
        _selectedFormat = MediaService.ImageFormat.Png;
        ChipMp3.IsChecked = true; // formato de áudio padrão
        ShowTab("foto");
    }

    private void TabButton_Click(object sender, RoutedEventArgs e)
        => ShowTab(((Button)sender).Tag as string);

    private void ShowTab(string? tab)
    {
        TabFoto.Visibility = tab == "foto" ? Visibility.Visible : Visibility.Collapsed;
        TabAudio.Visibility = tab == "audio" ? Visibility.Visible : Visibility.Collapsed;
        TabVideo.Visibility = tab == "video" ? Visibility.Visible : Visibility.Collapsed;
        TabCortes.Visibility = tab == "cortes" ? Visibility.Visible : Visibility.Collapsed;
        void Paint(Button b, bool on)
        {
            b.Background = on ? TabActiveBg : TabInactiveBg;
            b.Foreground = on ? TabActiveFg : (System.Windows.Media.Brush)Application.Current.Resources["BrushTextPrimary"];
            b.BorderBrush = on ? System.Windows.Media.Brushes.Transparent : (System.Windows.Media.Brush)Application.Current.Resources["BrushBorder"];
        }
        Paint(TabBtnFoto, tab == "foto");
        Paint(TabBtnAudio, tab == "audio");
        Paint(TabBtnVideo, tab == "video");
        Paint(TabBtnCortes, tab == "cortes");
    }

    private void Window_Loaded(object sender, RoutedEventArgs e)
    {
        _hwndSource = (HwndSource?)PresentationSource.FromVisual(this);
        ApplyRoundedCorners(2); // DWMWCP_ROUND
    }

    private static void ApplyRoundedCorners(int preference)
    {
        var win = Application.Current.MainWindow;
        if (win is null) return;
        var hwnd = new WindowInteropHelper(win).Handle;
        var val = preference;
        _ = NativeMethods.DwmSetWindowAttribute(
            hwnd, 33, ref val, System.Runtime.InteropServices.Marshal.SizeOf(typeof(int)));
    }

    private void TitleBar_MouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        var w = Window.GetWindow((DependencyObject)sender);
        w?.DragMove();
    }

    private void WindowButton_Click(object sender, RoutedEventArgs e)
    {
        var tag = ((Button)sender).Tag as string;
        switch (tag)
        {
            case "Min": WindowState = WindowState.Minimized; break;
            case "Max":
                WindowState = WindowState == WindowState.Maximized
                    ? WindowState.Normal : WindowState.Maximized;
                BtnMax.Content = WindowState == WindowState.Maximized ? "\uE923" : "\uE922";
                break;
            case "Close": Close(); break;
        }
    }

    // ─────────── seleção de arquivo ───────────

    private static string? PickFile(string filter, string title)
    {
        var dlg = new Microsoft.Win32.OpenFileDialog { Filter = filter, Title = title };
        return dlg.ShowDialog() == true ? dlg.FileName : null;
    }

    private void PhotoDrop_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
    {
        if (_busy) return;
        var p = PickFile("Imagens|*.jpg;*.jpeg;*.png;*.webp;*.bmp|Todos|*.*", "Selecionar foto");
        if (p is not null) SetPhoto(p);
    }

    private void VideoDrop_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
    {
        if (_busy) return;
        var p = PickFile("Vídeos|*.mp4;*.mkv;*.avi;*.mov;*.webm;*.flv;*.m4v|Todos|*.*", "Selecionar vídeo");
        if (p is not null) SetVideo(p);
    }

    private void SetPhoto(string path)
        {
            _photoPath = path;
            PhotoPlaceholder.Visibility = Visibility.Collapsed;
            PhotoPreview.Visibility = Visibility.Visible;
            try
            {
                // carrega a imagem na prévia (disposing the stream depois que o WPF decodifica)
                var bitmap = new System.Windows.Media.Imaging.BitmapImage();
                bitmap.BeginInit();
                bitmap.CacheOption = System.Windows.Media.Imaging.BitmapCacheOption.OnLoad;
                bitmap.UriSource = new Uri(path);
                bitmap.EndInit();
                bitmap.Freeze();
                PhotoPreviewImg.Source = bitmap;
            }
            catch
            {
                PhotoPreviewImg.Source = null;
            }
            PhotoPreviewName.Text = Path.GetFileName(path);
            PhotoDrop.ToolTip = path;
            Status($"Foto selecionada: {Path.GetFileName(path)}");
        }

        private void SetVideo(string path)
        {
            _videoPath = path;
            VideoPlaceholder.Visibility = Visibility.Collapsed;
            VideoPreview.Visibility = Visibility.Visible;
            VideoPreviewName.Text = Path.GetFileName(path);
            VideoDrop.ToolTip = path;
            Status($"Gerando prévia do vídeo…");

            // Extrai um frame do vídeo como thumbnail (async, em Task).
                    VideoPreviewImg.Source = null;
                    string? thumb = null;
                    Task.Run(() => thumb = _media.ExtractVideoThumbnail(path))
                        .ContinueWith(_ => Dispatcher.Invoke(() =>
                        {
                            if (string.IsNullOrEmpty(thumb))
                            {
                                Status($"Vídeo selecionado: {Path.GetFileName(path)}");
                                return;
                            }
                            try
                            {
                                var bmp = new System.Windows.Media.Imaging.BitmapImage();
                                bmp.BeginInit();
                                bmp.CacheOption = System.Windows.Media.Imaging.BitmapCacheOption.OnLoad;
                                bmp.UriSource = new Uri(thumb);
                                bmp.EndInit();
                                bmp.Freeze();
                                VideoPreviewImg.Source = bmp;
                                Status($"Vídeo selecionado: {Path.GetFileName(path)}");
                            }
                            catch { Status($"Vídeo selecionado: {Path.GetFileName(path)}"); }
                        }));
        }

    // ─────────── ÁUDIO ───────────

    private void AudioDrop_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
    {
        if (_busy) return;
        var p = PickFile("Áudios|*.mp3;*.wav;*.flac;*.ogg;*.oga;*.m4a;*.aac;*.wma;*.opus;*.aiff|Todos|*.*", "Selecionar áudio");
        if (p is not null) SetAudio(p);
    }

    private void SetAudio(string path)
    {
        _audioPath = path;
        AudioPlaceholder.Visibility = Visibility.Collapsed;
        AudioPreview.Visibility = Visibility.Visible;
        AudioPreviewName.Text = Path.GetFileName(path);
        AudioDrop.ToolTip = path;
        Status($"Áudio selecionado: {Path.GetFileName(path)} — escolha o formato de saída.");
    }

    private void AudioDrop_DragOver(object sender, DragEventArgs e)
    {
        e.Effects = e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
        e.Handled = true;
        AudioDrop.Background = HoverBg;
    }

    private void AudioDrop_DragLeave(object sender, DragEventArgs e)
        => AudioDrop.Background = SurfaceBg;

    private void AudioDrop_Drop(object sender, DragEventArgs e)
    {
        AudioDrop.Background = SurfaceBg;
        if (e.Data.GetData(DataFormats.FileDrop) is string[] files && files.Length > 0)
        {
            if (MediaService.IsAudio(files[0])) SetAudio(files[0]);
            else Status("Arraste um arquivo de áudio válido.");
        }
    }

    private void AudioChip_Checked(object sender, RoutedEventArgs e)
    {
        if (sender is not ToggleButton btn) return;
        foreach (var chip in new[] { ChipMp3, ChipWav, ChipFlac, ChipOgg, ChipM4a, ChipOpus })
            if (!ReferenceEquals(chip, btn) && chip.IsChecked == true) chip.IsChecked = false;
        // Mesmo comportamento do produto da Foto: escolher o formato com áudio carregado já converte.
        if (_audioPath is not null && !_busy)
            _ = ConvertAudioAsync();
    }

    private async Task ConvertAudioAsync()
    {
        if (_busy) return;
        if (_audioPath is null) { Status("Selecione um áudio primeiro — clique na área tracejada da aba Áudio."); return; }
        ToggleButton? sel = null;
        foreach (var chip in new[] { ChipMp3, ChipWav, ChipFlac, ChipOgg, ChipM4a, ChipOpus })
            if (chip.IsChecked == true) { sel = chip; break; }
        var ext = sel?.Tag as string ?? ".mp3";
        if (ext == Path.GetExtension(_audioPath).ToLowerInvariant())
        {
            Status("O áudio já está nesse formato. Escolha outro.");
            return;
        }
        await RunAsync($"Convertendo áudio para {ext.TrimStart('.')}…", async (prog, ct) =>
        {
            var outPath = await _media.ConvertAudioAsync(_audioPath!, ext, prog, ct);
            ShowOutput(outPath);
            return outPath;
        });
    }

    // ─────────── CORTES ───────────

    private void CutDrop_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
    {
        if (_busy) return;
        var p = PickFile("Áudios e vídeos|*.mp3;*.wav;*.flac;*.ogg;*.m4a;*.opus;*.mp4;*.mkv;*.avi;*.mov;*.webm|Todos|*.*", "Selecionar arquivo para corte");
        if (p is not null) SetCut(p);
    }

    private void SetCut(string path)
    {
        _cutPath = path;
        _cutKind = MediaService.IsVideo(path) ? "video" : "audio";
        CutPlaceholder.Visibility = Visibility.Collapsed;
        CutInfo.Visibility = Visibility.Visible;
        CutInfoName.Text = Path.GetFileName(path);
        CutDrop.ToolTip = path;
        Status($"Corte: {Path.GetFileName(path)} ({_cutKind}). Preencha início/fim (mm:ss) e recorte.");
    }

    private void CutDrop_DragOver(object sender, DragEventArgs e)
    {
        e.Effects = e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
        e.Handled = true;
        CutDrop.Background = HoverBg;
    }

    private void CutDrop_DragLeave(object sender, DragEventArgs e)
        => CutDrop.Background = SurfaceBg;

    private void CutDrop_Drop(object sender, DragEventArgs e)
    {
        CutDrop.Background = SurfaceBg;
        if (e.Data.GetData(DataFormats.FileDrop) is string[] files && files.Length > 0)
        {
            if (MediaService.IsAudio(files[0]) || MediaService.IsVideo(files[0])) SetCut(files[0]);
            else Status("Arraste um arquivo de áudio ou vídeo válido.");
        }
    }

    private static bool TryParseTime(string s, out double seconds)
    {
        seconds = 0;
        var parts = s.Trim().Split(':');
        if (parts.Length is not (2 or 3)) return false;
        double[] vals = Array.Empty<double>();
        foreach (var p in parts)
        {
            if (!double.TryParse(p, System.Globalization.NumberStyles.Float,
                    System.Globalization.CultureInfo.InvariantCulture, out var v) || v < 0)
                return false;
            vals = vals.Append(v).ToArray();
        }
        seconds = vals.Length == 2
            ? vals[0] * 60 + vals[1]
            : vals[0] * 3600 + vals[1] * 60 + vals[2];
        return true;
    }

    private async void BtnCut_Click(object sender, RoutedEventArgs e)
    {
        if (_busy) return;
        if (_cutPath is null) { Status("Arraste um áudio ou vídeo na área acima primeiro."); return; }
        if (!TryParseTime(CutStart.Text, out var start))
        { Status("Início inválido — use mm:ss ou hh:mm:ss (ex.: 01:30)."); return; }
        if (string.IsNullOrWhiteSpace(CutEnd.Text) || !TryParseTime(CutEnd.Text, out var end))
        { Status("Fim inválido — use mm:ss ou hh:mm:ss (ex.: 02:45)."); return; }
        if (end <= start)
        { Status("O fim precisa ser depois do início."); return; }
        if (_cutKind == "video")
        {
            Status("Corte de vídeo chega na M3 — por enquanto a aba Cortes atende áudio.");
            return;
        }
        await RunAsync("Recortando áudio…", async (prog, ct) =>
        {
            var outPath = await _media.TrimMediaAsync(_cutPath!, start, end, prog, ct);
            ShowOutput(outPath);
            return outPath;
        });
    }

    // ─────────── drag & drop ───────────

    private static readonly Brush HoverBg = new SolidColorBrush(Color.FromRgb(0x26, 0x26, 0x30));
    private static readonly Brush SurfaceBg = new SolidColorBrush(Color.FromRgb(0x16, 0x16, 0x1D));

    private void PhotoDrop_DragOver(object sender, DragEventArgs e)
    {
        e.Effects = e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
        e.Handled = true;
        PhotoDrop.Background = HoverBg;
    }

    private void PhotoDrop_DragLeave(object sender, DragEventArgs e)
        => PhotoDrop.Background = SurfaceBg;

    private void PhotoDrop_Drop(object sender, DragEventArgs e)
    {
        PhotoDrop.Background = SurfaceBg;
        if (e.Data.GetData(DataFormats.FileDrop) is string[] files && files.Length > 0)
        {
            if (MediaService.IsImage(files[0])) SetPhoto(files[0]);
            else Status("Arraste um arquivo de imagem válido.");
        }
    }

    private void VideoDrop_DragOver(object sender, DragEventArgs e)
    {
        e.Effects = e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
        e.Handled = true;
        VideoDrop.Background = HoverBg;
    }

    private void VideoDrop_DragLeave(object sender, DragEventArgs e)
        => VideoDrop.Background = SurfaceBg;

    private void VideoDrop_Drop(object sender, DragEventArgs e)
    {
        VideoDrop.Background = SurfaceBg;
        if (e.Data.GetData(DataFormats.FileDrop) is string[] files && files.Length > 0)
        {
            if (MediaService.IsVideo(files[0])) SetVideo(files[0]);
            else Status("Arraste um arquivo de vídeo válido.");
        }
    }

    // ─────────── conversões ───────────

    private void FormatChip_Checked(object sender, RoutedEventArgs e)
        {
            if (sender is not ToggleButton btn) return;
            _selectedFormat = Enum.Parse<MediaService.ImageFormat>((string)btn.Tag);
            foreach (var chip in new[] { ChipJpg, ChipPng, ChipWebp })
            {
                if (!ReferenceEquals(chip, btn) && chip.IsChecked == true)
                    chip.IsChecked = false;
            }
            Status($"Formato de saída: {_selectedFormat}");

            // Se já tem foto carregada, converte direto ao escolher o formato (comportamento do produto).
            if (_photoPath is not null && !_busy)
                _ = ConvertPhotoAsync();
        }

    private async void BtnConvertImage_Click(object sender, RoutedEventArgs e)
        => await ConvertPhotoAsync();

    private async Task ConvertPhotoAsync()
    {
        if (_busy) return;
        if (_photoPath is null) { Status("Selecione uma foto primeiro — clique na área tracejada da esquerda."); return; }
        var fmt = _selectedFormat ?? MediaService.ImageFormat.Png;
        if (MediaService.FormatToExt(fmt) == Path.GetExtension(_photoPath).ToLowerInvariant())
        {
            Status("A foto já está nesse formato. Escolha outro (JPG, PNG ou WEBP).");
            return;
        }

        await RunAsync($"Convertendo imagem para {fmt}…", async (prog, ct) =>
        {
            var outPath = await Task.Run(() => _media.ConvertImage(_photoPath!, fmt, prog), ct);
            ShowOutput(outPath);
            return outPath;
        });
    }

    private async void BtnExtractAudio_Click(object sender, RoutedEventArgs e)
        => await ExtractAudioAsync();

    private async Task ExtractAudioAsync()
    {
        if (_busy) return;
        if (_videoPath is null) { Status("Selecione um vídeo primeiro — clique na área tracejada da direita."); return; }
        await RunAsync("Extraindo áudio…", async (prog, ct) =>
        {
            var outPath = await _media.ExtractAudioAsync(_videoPath!, prog, ct);
            ShowOutput(outPath);
            return outPath;
        });
    }

    private async void BtnMute_Click(object sender, RoutedEventArgs e)
        => await MuteVideoAsync();

    private async Task MuteVideoAsync()
    {
        if (_busy) return;
        if (_videoPath is null) { Status("Selecione um vídeo primeiro — clique na área tracejada da direita."); return; }
        await RunAsync("Removendo áudio do vídeo…", async (prog, ct) =>
        {
            var outPath = await _media.MuteVideoAsync(_videoPath!, prog, ct);
            ShowOutput(outPath);
            return outPath;
        });
    }

    private async void BtnConvert_Click(object sender, RoutedEventArgs e)
        => await ConvertVideoAsync();

    private async Task ConvertVideoAsync()
    {
        if (_busy) return;
        if (_videoPath is null) { Status("Selecione um vídeo primeiro — clique na área tracejada da direita."); return; }

        var dlg = new Microsoft.Win32.SaveFileDialog
        {
            Title = "Salvar vídeo convertido",
            FileName = Path.GetFileNameWithoutExtension(_videoPath) + ".mp4",
            Filter = "MP4|*.mp4|MKV|*.mkv|AVI|*.avi|MOV|*.mov|WEBM|*.webm",
        };
        if (dlg.ShowDialog() != true || string.IsNullOrEmpty(dlg.FileName)) return;
        var ext = Path.GetExtension(dlg.FileName);

        await RunAsync($"Convertendo vídeo para {ext}…", async (prog, ct) =>
        {
            var outPath = await _media.ConvertVideoAsync(_videoPath!, ext, prog, ct);
            ShowOutput(outPath);
            return outPath;
        });
    }

    // ─────────── helpers ───────────

    private void Status(string msg) => StatusText.Text = msg;

    private void ShowOutput(string path)
    {
        Status($"Feito! Arquivo: {path}");
        System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
        {
            FileName = "explorer.exe",
            Arguments = $"/select, \"{path}\"",
            UseShellExecute = true,
        });
    }

    private async Task RunAsync(string initial, Func<IProgress<string>, CancellationToken, Task<string>> work)
    {
        _busy = true;
        BtnAudio.IsEnabled = BtnMute.IsEnabled = BtnConvert.IsEnabled = false;
        BtnCut.IsEnabled = false;
        foreach (var chip in new[] { ChipJpg, ChipPng, ChipWebp, ChipMp3, ChipWav, ChipFlac, ChipOgg, ChipM4a, ChipOpus })
            chip.IsEnabled = false;
        PhotoDrop.IsEnabled = VideoDrop.IsEnabled = false;
        AudioDrop.IsEnabled = CutDrop.IsEnabled = false;
        Status(initial);
        try
        {
            var cts = new CancellationTokenSource();
            var prog = new Progress<string>(Status);
            var result = await work(prog, cts.Token);
            Status(result);
        }
        catch (OperationCanceledException)
        {
            Status("Operação cancelada.");
        }
        catch (Exception ex)
        {
            Status($"Erro: {ex.Message}");
            MessageBox.Show(ex.Message, "Kit Midia", MessageBoxButton.OK, MessageBoxImage.Warning);
        }
        finally
        {
            _busy = false;
            BtnAudio.IsEnabled = BtnMute.IsEnabled = BtnConvert.IsEnabled = true;
            BtnCut.IsEnabled = true;
            foreach (var chip in new[] { ChipJpg, ChipPng, ChipWebp, ChipMp3, ChipWav, ChipFlac, ChipOgg, ChipM4a, ChipOpus })
                chip.IsEnabled = true;
            PhotoDrop.IsEnabled = VideoDrop.IsEnabled = true;
            AudioDrop.IsEnabled = CutDrop.IsEnabled = true;
        }
    }
}