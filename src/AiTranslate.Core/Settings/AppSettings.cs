using System.Text.Json;
using System.Text.Json.Serialization;
using AiTranslate.Core.Language;
using AiTranslate.Core.Translation;

namespace AiTranslate.Core.Settings;

public sealed class AppSettings
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        WriteIndented = true,
        Converters = { new JsonStringEnumConverter() },
    };

    public string BaseUrl { get; set; } = "https://api.openai.com/v1";

    public string Model { get; set; } = "gpt-4o-mini";

    public double Temperature { get; set; } = 0.2;

    public string Hotkey { get; set; } = "Ctrl+Alt+T";

    public bool ReleaseToTranslate { get; set; }

    public bool LaunchAtLogin { get; set; }

    public LanguagePair? ForcedDirection { get; set; }

    public int MinSelectionLength { get; set; } = 2;

    public int MaxSelectionLength { get; set; } = 500;

    public static AppSettings Load(string directory)
    {
        try
        {
            var path = Path.Combine(directory, "settings.json");
            if (!File.Exists(path))
                return new AppSettings();

            var json = File.ReadAllText(path);
            return JsonSerializer.Deserialize<AppSettings>(json, SerializerOptions) ?? new AppSettings();
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException)
        {
            return new AppSettings();
        }
    }

    public void Save(string directory)
    {
        Directory.CreateDirectory(directory);
        var path = Path.Combine(directory, "settings.json");
        File.WriteAllText(path, JsonSerializer.Serialize(this, SerializerOptions));
    }

    public OpenAiOptions ToOpenAiOptions(string apiKey)
        => new(BaseUrl, apiKey, Model, Temperature);
}
