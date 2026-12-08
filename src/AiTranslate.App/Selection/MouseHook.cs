using System.Runtime.InteropServices;

namespace AiTranslate.App.Selection;

public sealed class MouseGestureEventArgs : EventArgs
{
    public MouseGestureEventArgs(System.Drawing.Point down, System.Drawing.Point up)
    {
        Down = down;
        Up = up;
    }

    public System.Drawing.Point Down { get; }

    public System.Drawing.Point Up { get; }
}

public sealed class MouseHook : IDisposable
{
    private const int WhMouseLl = 14;
    private const int WmLButtonDown = 0x0201;
    private const int WmLButtonUp = 0x0202;

    private static MouseHook? _current;
    private static readonly HookProc Callback = HookCallback;
    private static System.Drawing.Point _down;
    private static bool _downCaptured;

    private IntPtr _handle;

    public event EventHandler<MouseGestureEventArgs>? LeftButtonUp;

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
        _downCaptured = false;
    }

    public void Dispose() => Stop();

    private static IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam)
    {
        if (nCode >= 0 && _current is not null)
        {
            var message = wParam.ToInt32();
            if (message == WmLButtonDown)
            {
                _down = ReadPoint(lParam);
                _downCaptured = true;
            }
            else if (message == WmLButtonUp)
            {
                var up = ReadPoint(lParam);
                var down = _downCaptured ? _down : up;
                _downCaptured = false;
                _current.LeftButtonUp?.Invoke(_current, new MouseGestureEventArgs(down, up));
            }
        }

        return CallNextHookEx(IntPtr.Zero, nCode, wParam, lParam);
    }

    private static System.Drawing.Point ReadPoint(IntPtr lParam)
    {
        var info = Marshal.PtrToStructure<MouseHookStruct>(lParam);
        return new System.Drawing.Point(info.Point.X, info.Point.Y);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MouseHookStruct
    {
        public NativePoint Point;
        public uint MouseData;
        public uint Flags;
        public uint Time;
        public IntPtr ExtraInfo;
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
