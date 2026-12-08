using System.Drawing;
using System.Windows.Forms;

namespace AiTranslate.App.Tray;

public sealed class TrayIconHost : IDisposable
{
    private readonly NotifyIcon _icon;

    public event EventHandler? TranslateRequested;
    public event EventHandler? SettingsRequested;
    public event EventHandler? ExitRequested;

    public TrayIconHost()
    {
        var menu = new ContextMenuStrip();
        menu.Items.Add("翻译", null, (_, _) => TranslateRequested?.Invoke(this, EventArgs.Empty));
        menu.Items.Add("设置", null, (_, _) => SettingsRequested?.Invoke(this, EventArgs.Empty));
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("退出", null, (_, _) => ExitRequested?.Invoke(this, EventArgs.Empty));

        _icon = new NotifyIcon
        {
            Icon = SystemIcons.Application,
            Text = "AiTranslate",
            Visible = true,
            ContextMenuStrip = menu,
        };
        _icon.DoubleClick += (_, _) => SettingsRequested?.Invoke(this, EventArgs.Empty);
    }

    public void Dispose()
    {
        _icon.Visible = false;
        _icon.Dispose();
    }
}
