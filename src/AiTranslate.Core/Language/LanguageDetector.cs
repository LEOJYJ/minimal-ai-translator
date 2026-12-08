namespace AiTranslate.Core.Language;

public static class LanguageDetector
{
    public static bool ContainsCjk(string text)
    {
        if (string.IsNullOrEmpty(text))
        {
            return false;
        }

        foreach (var c in Chars(text))
        {
            if (IsCjk(c))
            {
                return true;
            }
        }

        return false;
    }

    public static LanguagePair Detect(string text)
        => ContainsCjk(text) ? LanguagePair.ZhToEn : LanguagePair.EnToZh;

    private static IEnumerable<char> Chars(string text)
    {
        foreach (var c in text)
        {
            yield return c;
        }
    }

    private static bool IsCjk(char c)
        => (c >= '\u4E00' && c <= '\u9FFF')   // CJK Unified Ideographs
        || (c >= '\u3400' && c <= '\u4DBF')   // CJK Extension A
        || (c >= '\u3000' && c <= '\u303F');  // CJK punctuation
}
