using System.Net;
using System.Text;
using AiTranslate.Core.Translation;
using Xunit;

namespace AiTranslate.Core.Tests.Translation;

public class OpenAiCompatibleClientTests
{
    private sealed class StubHandler(string body) : HttpMessageHandler
    {
        public HttpRequestMessage? LastRequest { get; private set; }
        public string? LastBody { get; private set; }

        protected override async Task<HttpResponseMessage> SendAsync(
            HttpRequestMessage request, CancellationToken cancellationToken)
        {
            LastRequest = request;
            LastBody = await request.Content!.ReadAsStringAsync(cancellationToken);
            return new HttpResponseMessage(HttpStatusCode.OK)
            {
                Content = new StringContent(body, Encoding.UTF8, "text/event-stream"),
            };
        }
    }

    [Fact]
    public async Task Client_streams_deltas_and_posts_openai_body()
    {
        var body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n" +
                   "data: [DONE]\n\n";
        var handler = new StubHandler(body);
        var http = new HttpClient(handler);
        var client = new OpenAiCompatibleClient(
            new OpenAiOptions("https://x.test/v1/", "k", "m1", 0.2), http);

        var text = string.Concat(await client.StreamAsync("sys", "hello").ToListAsync());

        Assert.Equal("Hi", text);
        Assert.Equal("https://x.test/v1/chat/completions", handler.LastRequest!.RequestUri!.ToString());
        Assert.Contains("\"stream\":true", handler.LastBody);
        Assert.Contains("\"model\":\"m1\"", handler.LastBody);
        Assert.Contains("\"temperature\":0.2", handler.LastBody);
    }

    [Fact]
    public async Task Non_success_response_throws_with_status_and_shortest_error_line()
    {
        var handler = new ErrorHandler();
        var client = new OpenAiCompatibleClient(
            new OpenAiOptions("https://x.test/v1", "k", "m1"), new HttpClient(handler));

        var ex = await Assert.ThrowsAsync<InvalidOperationException>(
            async () => await client.StreamAsync("s", "u").ToListAsync());

        Assert.Contains("401", ex.Message);
        Assert.Contains("bad key", ex.Message);
    }

    private sealed class ErrorHandler : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(
            HttpRequestMessage request, CancellationToken cancellationToken)
            => Task.FromResult(new HttpResponseMessage(HttpStatusCode.Unauthorized)
            {
                Content = new StringContent(
                    "{\"error\":{\"message\":\"line one\\nbad key\"}}", Encoding.UTF8, "application/json"),
            });
    }
}
