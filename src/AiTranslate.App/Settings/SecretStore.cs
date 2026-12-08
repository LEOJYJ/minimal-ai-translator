using System.IO;
using System.Security.Cryptography;
using System.Text;

namespace AiTranslate.App.Settings;

public sealed class SecretStore
{
    private readonly string _filePath;

    public SecretStore(string filePath) => _filePath = filePath;

    public string? Load()
    {
        try
        {
            if (!File.Exists(_filePath))
                return null;

            var bytes = ProtectedData.Unprotect(
                File.ReadAllBytes(_filePath), null, DataProtectionScope.CurrentUser);
            return Encoding.UTF8.GetString(bytes);
        }
        catch (Exception ex) when (ex is CryptographicException or IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    public void Save(string apiKey)
    {
        var directory = Path.GetDirectoryName(Path.GetFullPath(_filePath));
        if (!string.IsNullOrEmpty(directory))
            Directory.CreateDirectory(directory);

        var bytes = ProtectedData.Protect(
            Encoding.UTF8.GetBytes(apiKey), null, DataProtectionScope.CurrentUser);
        File.WriteAllBytes(_filePath, bytes);
    }
}
