using System.Runtime.InteropServices;
using System.Threading;
using Clipboard = System.Windows.Clipboard;

namespace AiTranslate.App.Selection;

public sealed class ClipboardSelectionReader : ISelectionReader
{
    private const int VkControl = 0x11;
    private const int VkShift = 0x10;
    private const int VkMenu = 0x12;
    private const int VkLWin = 0x5B;
    private const int VkRWin = 0x5C;
    private const int VkC = 0x43;
    private const uint InputKeyboard = 1;
    private const uint KeyeventfKeyup = 0x0002;

    public string? ReadSelectedText()
    {
        var backup = new ClipboardBackup();
        var payload = backup.Save();
        var sequenceBefore = GetClipboardSequenceNumber();

        try
        {
            WaitForModifiersReleased(TimeSpan.FromMilliseconds(150));
            SendCtrlC();

            var deadline = Environment.TickCount64 + 150;
            while (Environment.TickCount64 < deadline)
            {
                if (GetClipboardSequenceNumber() != sequenceBefore)
                {
                    var text = TryReadClipboardText();
                    return string.IsNullOrWhiteSpace(text) ? null : text.Trim();
                }

                Thread.Sleep(10);
            }

            return null;
        }
        finally
        {
            if (payload.HasAnyContent)
                backup.Restore();
        }
    }

    private static string? TryReadClipboardText()
    {
        try
        {
            return Clipboard.ContainsText() ? Clipboard.GetText() : null;
        }
        catch (ExternalException)
        {
            return null;
        }
    }

    private static void WaitForModifiersReleased(TimeSpan timeout)
    {
        var deadline = Environment.TickCount64 + (long)timeout.TotalMilliseconds;
        while (Environment.TickCount64 < deadline)
        {
            if (!IsAnyModifierDown())
                return;

            Thread.Sleep(10);
        }
    }

    private static bool IsAnyModifierDown()
        => (GetAsyncKeyState(VkControl) & 0x8000) != 0
           || (GetAsyncKeyState(VkShift) & 0x8000) != 0
           || (GetAsyncKeyState(VkMenu) & 0x8000) != 0
           || (GetAsyncKeyState(VkLWin) & 0x8000) != 0
           || (GetAsyncKeyState(VkRWin) & 0x8000) != 0;

    private static void SendCtrlC()
    {
        var inputs = new[]
        {
            KeyInput(VkControl, down: true),
            KeyInput(VkC, down: true),
            KeyInput(VkC, down: false),
            KeyInput(VkControl, down: false),
        };

        SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<Input>());
    }

    private static Input KeyInput(int virtualKey, bool down) => new()
    {
        type = InputKeyboard,
        u = new InputUnion
        {
            ki = new KeyboardInput
            {
                wVk = (ushort)virtualKey,
                dwFlags = down ? 0 : KeyeventfKeyup,
            },
        },
    };

    [StructLayout(LayoutKind.Sequential)]
    private struct Input
    {
        public uint type;
        public InputUnion u;
    }

    [StructLayout(LayoutKind.Explicit)]
    private struct InputUnion
    {
        [FieldOffset(0)] public MouseInput mi;
        [FieldOffset(0)] public KeyboardInput ki;
        [FieldOffset(0)] public HardwareInput hi;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput
    {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct KeyboardInput
    {
        public ushort wVk;
        public ushort wScan;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct HardwareInput
    {
        public uint uMsg;
        public ushort wParamL;
        public ushort wParamH;
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint count, Input[] inputs, int size);

    [DllImport("user32.dll")]
    private static extern short GetAsyncKeyState(int virtualKey);

    [DllImport("user32.dll")]
    private static extern uint GetClipboardSequenceNumber();
}
