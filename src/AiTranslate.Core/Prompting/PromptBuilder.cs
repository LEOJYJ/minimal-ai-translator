using System.Text;
using AiTranslate.Core.Language;

namespace AiTranslate.Core.Prompting;

public static class PromptBuilder
{
    public const int Version = 1;
    public const int MaxInputChars = 4000;

    public static string BuildSystemPrompt(
        LanguagePair direction,
        IReadOnlyList<(string Source, string Target)> terms)
    {
        var target = direction == LanguagePair.EnToZh ? "中文" : "English";
        var sb = new StringBuilder();
        sb.AppendLine($"你是中英互译引擎。把用户输入翻译成{target}，只输出译文。");
        sb.AppendLine("不要解释、不要加前言、不要加引号或标注。");
        sb.AppendLine("保留原文的 Markdown 结构、代码块、占位符、数字与单位，不得改写。");

        if (terms.Count > 0)
        {
            sb.AppendLine();
            sb.AppendLine("术语表：以下词条必须按指定译法，不得改写。");
            foreach (var (source, termTarget) in terms)
            {
                sb.AppendLine($"{source} => {termTarget}");
            }
        }

        return sb.ToString().TrimEnd();
    }

    public static string Truncate(string text, out bool truncated)
    {
        if (text.Length <= MaxInputChars)
        {
            truncated = false;
            return text;
        }

        truncated = true;
        return text[..MaxInputChars];
    }
}
