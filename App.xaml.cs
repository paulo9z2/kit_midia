using System.Windows;

namespace KitMidia;

public partial class App : Application
{
    public App()
    {
        // Global unhandled-exception handlers: nunca deixar o app morrer silenciosamente.
        DispatcherUnhandledException += (_, e) =>
        {
            MessageBox.Show(
                $"Erro inesperado:\n{e.Exception.Message}\n\nO app continuará em execução.",
                "Kit Midia — erro",
                MessageBoxButton.OK,
                MessageBoxImage.Warning);
            e.Handled = true;
        };
    }
}