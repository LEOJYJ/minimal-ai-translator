using System.IO;

namespace AiTranslate.App;

internal static class AppPaths
{
    public static string SettingsDir { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "AiTranslateTools");

    public static string SecretPath => Path.Combine(SettingsDir, "secret.bin");

    public static string GlossaryPath => Path.Combine(SettingsDir, "glossary.csv");

    public static string CachePath => Path.Combine(SettingsDir, "cache.db");
}
