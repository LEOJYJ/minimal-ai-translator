using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using AiTranslate.Core.Language;
using AiTranslate.Core.Translation;
using Microsoft.Data.Sqlite;

namespace AiTranslate.Core.Cache;

public sealed class TranslationCache : IDisposable
{
    private const char FieldSeparator = '\u001f';

    private readonly SqliteConnection _connection;
    private readonly int _maxRows;

    public TranslationCache(string dbPath, int maxRows = 20000)
    {
        _maxRows = maxRows;
        var directory = Path.GetDirectoryName(Path.GetFullPath(dbPath));
        if (!string.IsNullOrEmpty(directory))
            Directory.CreateDirectory(directory);

        _connection = new SqliteConnection($"Data Source={dbPath}");
        _connection.Open();

        using var command = _connection.CreateCommand();
        command.CommandText =
            """
            CREATE TABLE IF NOT EXISTS cache (
                key TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                target TEXT NOT NULL,
                created INTEGER NOT NULL
            );
            """;
        command.ExecuteNonQuery();
    }

    public static string ComputeKey(
        string sentText,
        LanguagePair direction,
        OpenAiOptions options,
        string glossaryVersion,
        int promptVersion)
    {
        var material = string.Join(
            FieldSeparator,
            sentText,
            direction.ToString(),
            options.Model,
            options.BaseUrl,
            options.Temperature.ToString("R", CultureInfo.InvariantCulture),
            glossaryVersion,
            promptVersion.ToString(CultureInfo.InvariantCulture));

        var hash = SHA256.HashData(Encoding.UTF8.GetBytes(material));
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    public bool TryGet(string key, out string translation)
    {
        using var command = _connection.CreateCommand();
        command.CommandText = "SELECT target FROM cache WHERE key = $key";
        command.Parameters.AddWithValue("$key", key);
        var result = command.ExecuteScalar();

        if (result is string text)
        {
            translation = text;
            return true;
        }

        translation = string.Empty;
        return false;
    }

    public void Put(string key, string sentText, string translation)
    {
        using (var command = _connection.CreateCommand())
        {
            command.CommandText =
                """
                INSERT OR REPLACE INTO cache (key, source, target, created)
                VALUES ($key, $source, $target, $created);
                """;
            command.Parameters.AddWithValue("$key", key);
            command.Parameters.AddWithValue("$source", sentText);
            command.Parameters.AddWithValue("$target", translation);
            command.Parameters.AddWithValue(
                "$created", DateTimeOffset.UtcNow.ToUnixTimeMilliseconds());
            command.ExecuteNonQuery();
        }

        var excess = Count - _maxRows;
        if (excess <= 0)
            return;

        using var evict = _connection.CreateCommand();
        evict.CommandText =
            """
            DELETE FROM cache WHERE key IN (
                SELECT key FROM cache ORDER BY created, rowid LIMIT $excess
            );
            """;
        evict.Parameters.AddWithValue("$excess", excess);
        evict.ExecuteNonQuery();
    }

    public int Count
    {
        get
        {
            using var command = _connection.CreateCommand();
            command.CommandText = "SELECT COUNT(*) FROM cache";
            return Convert.ToInt32(command.ExecuteScalar(), CultureInfo.InvariantCulture);
        }
    }

    public void Clear()
    {
        using var command = _connection.CreateCommand();
        command.CommandText = "DELETE FROM cache";
        command.ExecuteNonQuery();
    }

    public void Dispose() => _connection.Dispose();
}
