using System.Runtime.InteropServices;

namespace AiTranslate.App.Selection;

public sealed class MouseHook : IDisposable
{
    private const int WhMouseLl = 14;
    private const int WmLButtonUp = 0x0202;

    private static MouseHook? _current;
    private static readonly HookProc Callback = HookCallback;

    private IntPtr _handle;

    public event EventHandler? LeftButtonUp;

    public void Start()
    {
        if (_handle != IntPtr.Zero)
            return;

        _current = this;
        _handle = SetWindowsHookEx(WhMouseLl, Callback, GetModuleHandle(null), 0);
    }

    public void Stop()
    {
        if (_handle == IntPtr.Zero)
            return;

        UnhookWindowsHookEx(_handle);
        _handle = IntPtr.Zero;
        _current = null;
    }

    public void Dispose() => Stop();

    private static IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam)
    {
        if (nCode >= 0 && wParam == new IntPtr(WmLButtonUp))
            _current?.LeftButtonUp?.Invoke(_current, EventArgs.Empty);

        return CallNextHookEx(IntPtr.Zero, nCode, wParam, lParam);
    }

    private delegate IntPtr HookProc(int nCode, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern IntPtr SetWindowsHookEx(int idHook, HookProc lpfn, IntPtr hMod, uint dwThreadId);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool UnhookWindowsHookEx(IntPtr hhk);

    [DllImport("user32.dll")]
    private static extern IntPtr CallNextHookEx(IntPtr hhk, int nCode, IntPtr wParam, IntPtr lParam);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr GetModuleHandle(string? lpModuleName);
}
