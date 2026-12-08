namespace AiTranslate.Core.Tests;

public static class TestHelpers
{
    public static async Task<List<T>> ToListAsync<T>(
        this IAsyncEnumerable<T> source, CancellationToken ct = default)
    {
        var list = new List<T>();
        await foreach (var item in source.WithCancellation(ct))
        {
            list.Add(item);
        }

        return list;
    }
}
