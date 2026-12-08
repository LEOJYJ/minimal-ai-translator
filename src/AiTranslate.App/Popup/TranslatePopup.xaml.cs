using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using Key = System.Windows.Input.Key;
using KeyEventArgs = System.Windows.Input.KeyEventArgs;
using Keyboard = System.Windows.Input.Keyboard;
using ModifierKeys = System.Windows.Input.ModifierKeys;
using MouseButton = System.Windows.Input.MouseButton;
using MouseButtonEventArgs = System.Windows.Input.MouseButtonEventArgs;

namespace AiTranslate.App.Popup;

public partial class TranslatePopup : Window
{
    private const int GwlExstyle = -20;
    private const long WsExNoactivate = 0x08000000L;
    private const long WsExToolwindow = 0x00000080L;

    private bool _sourceExpanded;
    private bool _activated;

    public TranslatePopup()
    {
        InitializeComponent();
        SourceInitialized += OnSourceInitialized;
        Deactivated += OnDeactivated;
        KeyDown += OnKeyDown;
        PreviewMouseDown += OnPreviewMouseDown;
        MouseLeftButtonDown += OnWindowMouseDown;
    }

    public event EventHandler? RetryRequested;

    public bool Locked { get; private set; }

    public string TranslationText => TranslationBox.Text;

    public void Prepare(string sourceText, string? directionLabel)
    {
        SourceBlock.Text = sourceText.Replace('\r', ' ').Replace('\n', ' ');
        _sourceExpanded = false;
        SourceBlock.MaxHeight = 16;
        TranslationBox.Text = string.Empty;
        StatusBlock.Text = directionLabel ?? string.Empty;
        CachedBadge.Visibility = Visibility.Collapsed;
        TruncatedBadge.Visibility = Visibility.Collapsed;
        Locked = false;
        LockButton.Content = "锁定";
    }

    public void BeginStream()
    {
        TranslationBox.Text = string.Empty;
        StatusBlock.Text = "翻译中…";
        CachedBadge.Visibility = Visibility.Collapsed;
        TruncatedBadge.Visibility = Visibility.Collapsed;
    }

    public void Append(string delta)
    {
        TranslationBox.AppendText(delta);
        TranslationBox.ScrollToEnd();
    }

    public void SetCached() => CachedBadge.Visibility = Visibility.Visible;

    public void SetTruncated() => TruncatedBadge.Visibility = Visibility.Visible;

    public void SetError(string message) => StatusBlock.Text = message;

    public void SetStatus(string message) => StatusBlock.Text = message;

    public new void Hide()
    {
        _activated = false;
        SetNoActivate(true);
        base.Hide();
    }

    private void OnSourceInitialized(object? sender, EventArgs e)
    {
        var handle = new WindowInteropHelper(this).Handle;
        SetNoActivate(true);
        _ = handle;
    }

    private void SetNoActivate(bool enabled)
    {
        var handle = new WindowInteropHelper(this).Handle;
        if (handle == IntPtr.Zero)
            return;

        var style = GetWindowLongPtr(handle, GwlExstyle).ToInt64();
        style |= WsExToolwindow;
        style = enabled ? style | WsExNoactivate : style & ~WsExNoactivate;
        SetWindowLongPtr(handle, GwlExstyle, new IntPtr(style));
    }

    private void OnPreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (_activated)
            return;

        _activated = true;
        SetNoActivate(false);
        Activate();
    }

    private void OnDeactivated(object? sender, EventArgs e)
    {
        if (Locked)
            return;

        if (_activated)
            Hide();
    }

    private void OnKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Escape)
        {
            Hide();
            e.Handled = true;
            return;
        }

        if (e.Key == Key.C && Keyboard.Modifiers == ModifierKeys.Control)
        {
            CopyTranslation();
            e.Handled = true;
        }
    }

    private void OnWindowMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (!Locked)
            return;

        try
        {
            DragMove();
        }
        catch (InvalidOperationException)
        {
        }
    }

    private void SourceBlock_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
    {
        _sourceExpanded = !_sourceExpanded;
        SourceBlock.MaxHeight = _sourceExpanded ? 72 : 16;
        SourceBlock.TextWrapping = _sourceExpanded ? TextWrapping.Wrap : TextWrapping.NoWrap;
        e.Handled = true;
    }

    private void CopyButton_Click(object sender, RoutedEventArgs e) => CopyTranslation();

    private void CopyTranslation()
    {
        var text = TranslationBox.Text;
        if (string.IsNullOrEmpty(text))
            return;

        try
        {
            System.Windows.Clipboard.SetText(text);
            StatusBlock.Text = "已复制";
        }
        catch (Exception ex) when (ex is COMException or ExternalException)
        {
            StatusBlock.Text = "复制失败";
        }
    }

    private void RetryButton_Click(object sender, RoutedEventArgs e) => RetryRequested?.Invoke(this, EventArgs.Empty);

    private void LockButton_Click(object sender, RoutedEventArgs e)
    {
        Locked = !Locked;
        LockButton.Content = Locked ? "取消锁定" : "锁定";
        if (Locked)
            SetStatus("已锁定");
    }

    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")]
    private static extern IntPtr GetWindowLongPtr(IntPtr hWnd, int nIndex);

    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")]
    private static extern IntPtr SetWindowLongPtr(IntPtr hWnd, int nIndex, IntPtr dwNewLong);
}
