using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Text;
using System.Windows;
using AiTranslate.App.Tray;
using AiTranslate.Core.Language;
using AiTranslate.Core.Settings;
using AiTranslate.Core.Translation;

namespace AiTranslate.App.Settings;

public partial class SettingsWindow : Window
{
    private readonly string _settingsDir;
    private readonly Action? _clearCache;

    public AppSettings Settings { get; private set; }

    public string ApiKey { get; private set; }

    public SettingsWindow(AppSettings settings, string apiKey, string settingsDir, Action? clearCache = null)
    {
        InitializeComponent();
        Settings = settings;
        ApiKey = apiKey;
        _settingsDir = settingsDir;
        _clearCache = clearCache;

        TxBaseUrl.Text = settings.BaseUrl;
        PbKey.Password = apiKey;
        TxModel.Text = settings.Model;
        TxTemperature.Text = settings.Temperature.ToString(System.Globalization.CultureInfo.InvariantCulture);
        TxHotkey.Text = settings.Hotkey;
        CbDirection.SelectedIndex = settings.ForcedDirection switch
        {
            LanguagePair.EnToZh => 1,
            LanguagePair.ZhToEn => 2,
            _ => 0,
        };
        CbRelease.IsChecked = settings.ReleaseToTranslate;
        CbLogin.IsChecked = settings.LaunchAtLogin;
    }

    private void BtnGlossary_Click(object sender, RoutedEventArgs e)
    {
        var path = Path.Combine(_settingsDir, "glossary.csv");
        if (!File.Exists(path))
            File.WriteAllText(path, "source,target\r\n", new UTF8Encoding(true));

        Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
    }

    private void BtnClearCache_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            _clearCache?.Invoke();
            LblStatus.Text = "缓存已清空。";
        }
        catch (Exception ex)
        {
            LblStatus.Text = "清空失败：" + ex.Message;
        }
    }

    private async void BtnTest_Click(object sender, RoutedEventArgs e)
    {
        BtnTest.IsEnabled = false;
        LblStatus.Text = "连接中…";
        try
        {
            var options = BuildSettings().ToOpenAiOptions(PbKey.Password);
            using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
            var client = new OpenAiCompatibleClient(options, http);
            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(15));
            var text = new StringBuilder();
            await foreach (var delta in client.StreamAsync("You are a translator.", "hello", cts.Token))
            {
                text.Append(delta);
                if (text.Length > 40) break;
            }
            LblStatus.Text = text.Length > 0 ? "连接成功：" + text.ToString(0, Math.Min(40, text.Length)) : "连接成功，但未返回内容。";
        }
        catch (Exception ex)
        {
            LblStatus.Text = "失败：" + ex.Message;
        }
        finally
        {
            BtnTest.IsEnabled = true;
        }
    }

    private void BtnSave_Click(object sender, RoutedEventArgs e)
    {
        if (!double.TryParse(TxTemperature.Text, System.Globalization.NumberStyles.Float,
                System.Globalization.CultureInfo.InvariantCulture, out var temperature))
        {
            LblStatus.Text = "温度必须是数字。";
            return;
        }

        if (!HotkeyManager.IsValid(TxHotkey.Text))
        {
            LblStatus.Text = "热键无效，示例：Ctrl+Alt+T。";
            return;
        }

        if (string.IsNullOrWhiteSpace(TxBaseUrl.Text) || string.IsNullOrWhiteSpace(TxModel.Text))
        {
            LblStatus.Text = "接口地址和模型不能为空。";
            return;
        }

        Settings = BuildSettings();
        Settings.Temperature = temperature;
        ApiKey = PbKey.Password;
        DialogResult = true;
    }

    private AppSettings BuildSettings()
    {
        var copy = new AppSettings
        {
            BaseUrl = TxBaseUrl.Text.Trim(),
            Model = TxModel.Text.Trim(),
            Hotkey = TxHotkey.Text.Trim(),
            ReleaseToTranslate = CbRelease.IsChecked == true,
            LaunchAtLogin = CbLogin.IsChecked == true,
            ForcedDirection = CbDirection.SelectedIndex switch
            {
                1 => LanguagePair.EnToZh,
                2 => LanguagePair.ZhToEn,
                _ => null,
            },
            MinSelectionLength = Settings.MinSelectionLength,
            MaxSelectionLength = Settings.MaxSelectionLength,
        };

        if (double.TryParse(TxTemperature.Text, System.Globalization.NumberStyles.Float,
                System.Globalization.CultureInfo.InvariantCulture, out var temperature))
            copy.Temperature = temperature;

        return copy;
    }
}
