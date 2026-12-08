using AiTranslate.Core.Selection;

namespace AiTranslate.App.Selection;

public interface IClipboardBackup
{
    ClipboardPayload Save();

    void Restore();
}
