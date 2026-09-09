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
    private MediaService.ImageFormat? _selectedFormat;
    private bool _busy;

    // cantos arredondados do DWM (estilo WinUI3) — reaplica ao maximizar
    private HwndSource? _hwndSource;

    public MainWindow()
    {
        InitializeComponent();
        ChipPng.IsChecked = true; // formato padrão
        _selectedFormat = MediaService.ImageFormat.Png;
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
        PhotoDrop.IsEnabled = VideoDrop.IsEnabled = false;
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
            PhotoDrop.IsEnabled = VideoDrop.IsEnabled = true;
        }
    }
}