using System.Runtime.InteropServices;
using AiTranslate.Core.Selection;
using Clipboard = System.Windows.Clipboard;
using DataObject = System.Windows.DataObject;
using IDataObject = System.Windows.IDataObject;

namespace AiTranslate.App.Selection;

public sealed class ClipboardBackup : IClipboardBackup
{
    private IDataObject? _snapshot;
    private ClipboardPayload _payload = ClipboardPayload.Empty;

    public ClipboardPayload Save()
    {
        _snapshot = null;
        _payload = ClipboardPayload.Empty;

        IDataObject? original;
        try
        {
            original = Clipboard.GetDataObject();
        }
        catch (ExternalException)
        {
            return _payload;
        }

        if (original is null)
            return _payload;

        _snapshot = SnapshotAllFormats(original);

        string? text = null;
        string[]? files = null;
        var hasImage = false;

        try
        {
            text = original.GetData(DataFormats.UnicodeText) as string;
        }
        catch (ExternalException)
        {
        }

        try
        {
            files = original.GetData(DataFormats.FileDrop) as string[];
        }
        catch (ExternalException)
        {
        }

        try
        {
            hasImage = original.GetDataPresent(DataFormats.Bitmap)
                       || original.GetDataPresent("PNG", autoConvert: false)
                       || original.GetDataPresent("DeviceIndependentBitmap", autoConvert: false)
                       || original.GetDataPresent("DIB", autoConvert: false);
        }
        catch (ExternalException)
        {
        }

        _payload = new ClipboardPayload(text, files, hasImage);
        return _payload;
    }

    public void Restore()
    {
        if (_snapshot is not null)
        {
            try
            {
                Clipboard.SetDataObject(_snapshot, true);
            }
            catch (Exception ex) when (ex is ExternalException or COMException)
            {
            }

            return;
        }

        if (!_payload.HasText && !_payload.HasFiles)
            return;

        try
        {
            var data = new DataObject();
            if (_payload.HasText)
                data.SetData(DataFormats.UnicodeText, _payload.Text!);
            if (_payload.HasFiles)
                data.SetData(DataFormats.FileDrop, _payload.Files!);

            Clipboard.SetDataObject(data, true);
            return;
        }
        catch (Exception ex) when (ex is ExternalException or COMException)
        {
        }

        if (_payload.HasText)
        {
            try
            {
                Clipboard.SetText(_payload.Text!);
            }
            catch (Exception ex) when (ex is ExternalException or COMException)
            {
            }
        }
    }

    private static IDataObject? SnapshotAllFormats(IDataObject original)
    {
        string[] formats;
        try
        {
            formats = original.GetFormats(autoConvert: false);
        }
        catch (Exception ex) when (ex is ExternalException or COMException)
        {
            formats = Array.Empty<string>();
        }

        if (formats.Length == 0)
            return null;

        var snapshot = new DataObject();
        var copied = false;

        foreach (var format in formats)
        {
            try
            {
                var data = original.GetData(format, autoConvert: false);
                if (data is null)
                    continue;

                snapshot.SetData(format, data);
                copied = true;
            }
            catch (Exception ex) when (ex is ExternalException or COMException or InvalidOperationException)
            {
                // 延迟渲染或自定义格式取不到数据时跳过单个格式，其余照常保存。
            }
        }

        return copied ? snapshot : null;
    }
}
