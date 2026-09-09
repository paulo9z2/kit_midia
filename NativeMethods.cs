using System;
using System.Runtime.InteropServices;

namespace KitMidia;

/// <summary>P/Invoke mínimo para cantos arredondados nativos (DWM) estilo WinUI3/Windows 11.</summary>
internal static class NativeMethods
{
    /// <summary>DwmSetWindowAttribute — permite definir a preferência de canto da janela (Win11).</summary>
    [DllImport("dwmapi.dll", PreserveSig = true)]
    public static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int pv, int cbAttr);
}