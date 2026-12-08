using System.Security.Cryptography;
using System.Text;

namespace AiTranslate.Core.Glossary;

public sealed class GlossaryStore
{
    private static readonly GlossaryEntry[] NoEntries = [];

    private GlossaryStore(IReadOnlyList<GlossaryEntry> entries, string version)
    {
        Entries = entries;
        Version = version;
    }

    public static GlossaryStore Empty { get; } = new(NoEntries, "empty");

    public IReadOnlyList<GlossaryEntry> Entries { get; }

    public string Version { get; }

    public static GlossaryStore Load(string csvPath)
    {
        if (!File.Exists(csvPath))
        {
            return Empty;
        }

        var bytes = File.ReadAllBytes(csvPath);
        var version = Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant()[..12];
        var text = Encoding.UTF8.GetString(bytes).TrimStart('\uFEFF');
        var entries = new List<GlossaryEntry>();

        var first = true;
        foreach (var rawLine in text.Split('\n'))
        {
            var line = rawLine.TrimEnd('\r').Trim();
            if (line.Length == 0 || line.StartsWith('#'))
            {
                continue;
            }

            if (first)
            {
                first = false;
                if (line.Equals("source,target", StringComparison.OrdinalIgnoreCase))
                {
                    continue;
                }
            }

            var comma = line.IndexOf(',');
            if (comma <= 0 || comma == line.Length - 1)
            {
                continue;
            }

            var source = line[..comma].Trim();
            var target = line[(comma + 1)..].Trim();
            if (source.Length == 0 || target.Length == 0)
            {
                continue;
            }

            entries.Add(new GlossaryEntry(source, target));
        }

        return new GlossaryStore(entries, version);
    }
}
