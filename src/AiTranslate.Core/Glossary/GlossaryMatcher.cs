using System.Text.RegularExpressions;
using AiTranslate.Core.Language;

namespace AiTranslate.Core.Glossary;

public static class GlossaryMatcher
{
    public static IReadOnlyList<(string Source, string Target)> Match(
        string text,
        IReadOnlyList<GlossaryEntry> entries,
        LanguagePair direction)
    {
        if (string.IsNullOrEmpty(text) || entries.Count == 0)
        {
            return [];
        }

        var hits = new List<(int Index, int Order, string Source, string Target)>();

        for (var i = 0; i < entries.Count; i++)
        {
            var entry = entries[i];
            var (needle, source, target) = direction == LanguagePair.EnToZh
                ? (entry.Source, entry.Source, entry.Target)
                : (entry.Target, entry.Target, entry.Source);

            var index = direction == LanguagePair.EnToZh
                ? IndexOfAsciiWord(text, needle)
                : text.IndexOf(needle, StringComparison.Ordinal);

            if (index >= 0)
            {
                hits.Add((index, i, source, target));
            }
        }

        return hits
            .OrderBy(h => h.Index)
            .ThenBy(h => h.Order)
            .Select(h => (h.Source, h.Target))
            .ToList();
    }

    private static int IndexOfAsciiWord(string text, string word)
    {
        if (word.Length == 0)
        {
            return -1;
        }

        var match = Regex.Match(
            text,
            $@"\b{Regex.Escape(word)}\b",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        return match.Success ? match.Index : -1;
    }
}
