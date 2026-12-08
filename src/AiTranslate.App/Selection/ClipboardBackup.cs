using System.Runtime.InteropServices;
using AiTranslate.Core.Selection;
using Clipboard = System.Windows.Clipboard;
using DataObject = System.Windows.DataObject;
using IDataObject = System.Windows.IDataObject;

namespace AiTranslate.App.Selection;

public sealed class ClipboardBackup : IClipboardBackup
{
    private IDataObject? _original;
    private ClipboardPayload _payload = ClipboardPayload.Empty;

    public ClipboardPayload Save()
    {
        _original = null;
        _payload = ClipboardPayload.Empty;

        try
        {
            _original = Clipboard.GetDataObject();
        }
        catch (ExternalException)
        {
            return _payload;
        }

        if (_original is null)
            return _payload;

        string? text = null;
        string[]? files = null;
        var hasImage = false;

        try
        {
            text = _original.GetData(DataFormats.UnicodeText) as string;
        }
        catch (ExternalException)
        {
        }

        try
        {
            files = _original.GetData(DataFormats.FileDrop) as string[];
        }
        catch (ExternalException)
        {
        }

        try
        {
            hasImage = _original.GetDataPresent(DataFormats.Bitmap);
        }
        catch (ExternalException)
        {
        }

        _payload = new ClipboardPayload(text, files, hasImage);
        return _payload;
    }

    public void Restore()
    {
        if (!_payload.HasAnyContent)
            return;

        if (_original is not null)
        {
            try
            {
                Clipboard.SetDataObject(_original, true);
                return;
            }
            catch (ExternalException)
            {
            }
        }

        try
        {
            var data = new DataObject();
            if (_payload.HasText)
                data.SetData(DataFormats.UnicodeText, _payload.Text!);
            if (_payload.HasFiles)
                data.SetData(DataFormats.FileDrop, _payload.Files!);

            if (_payload.HasText || _payload.HasFiles)
            {
                Clipboard.SetDataObject(data, true);
                return;
            }
        }
        catch (ExternalException)
        {
        }

        if (_payload.HasText)
        {
            try
            {
                Clipboard.SetText(_payload.Text!);
            }
            catch (ExternalException)
            {
            }
        }
    }
}
