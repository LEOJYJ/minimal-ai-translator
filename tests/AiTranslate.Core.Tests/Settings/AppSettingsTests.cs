using AiTranslate.Core.Language;
using AiTranslate.Core.Settings;
using Xunit;

namespace AiTranslate.Core.Tests.Settings;

public class AppSettingsTests
{
    [Fact]
    public void Defaults_match_spec()
    {
        var s = new AppSettings();
        Assert.Equal("https://api.openai.com/v1", s.BaseUrl);
        Assert.Equal("gpt-4o-mini", s.Model);
        Assert.Equal(0.2, s.Temperature);
        Assert.Equal("Ctrl+Alt+T", s.Hotkey);
        Assert.False(s.ReleaseToTranslate);
        Assert.Null(s.ForcedDirection);
        Assert.Equal(2, s.MinSelectionLength);
        Assert.Equal(500, s.MaxSelectionLength);
    }

    [Fact]
    public void Save_then_load_roundtrips()
    {
        var dir = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString());
        var s = new AppSettings
        {
            Model = "m2",
            ReleaseToTranslate = true,
            ForcedDirection = LanguagePair.ZhToEn,
        };
        s.Save(dir);
        var loaded = AppSettings.Load(dir);
        Assert.Equal("m2", loaded.Model);
        Assert.True(loaded.ReleaseToTranslate);
        Assert.Equal(LanguagePair.ZhToEn, loaded.ForcedDirection);
    }

    [Fact]
    public void Saved_json_contains_no_secret()
    {
        var dir = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString());
        new AppSettings { Model = "k-123" }.Save(dir);
        Assert.DoesNotContain("apiKey", File.ReadAllText(Path.Combine(dir, "settings.json")));
    }

    [Fact]
    public void Missing_settings_file_yields_defaults()
        => Assert.Equal("gpt-4o-mini",
            AppSettings.Load(Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString())).Model);

    [Fact]
    public void Corrupt_json_yields_defaults_without_throwing()
    {
        var dir = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString());
        Directory.CreateDirectory(dir);
        File.WriteAllText(Path.Combine(dir, "settings.json"), "{ not json");
        Assert.Equal(0.2, AppSettings.Load(dir).Temperature);
    }

    [Fact]
    public void ToOpenAiOptions_carries_values_and_key()
    {
        var options = new AppSettings { Model = "m3", Temperature = 0.5 }.ToOpenAiOptions("secret");
        Assert.Equal("m3", options.Model);
        Assert.Equal(0.5, options.Temperature);
        Assert.Equal("secret", options.ApiKey);
    }
}
