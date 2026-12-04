using System.Net;
using System.Net.Http;
using System.Text;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using MinPlayer.App;

[TestClass]
public sealed class UpdateTests
{
    [TestMethod]
    [DataRow("1.0.0", "v1.0.0", false)]
    [DataRow("1.0.0", "v1.0.1", true)]
    [DataRow("1.10.0", "v1.9.0", false)]
    [DataRow("1.0.0-beta.3", "v1.0.0", true)]
    public async Task ReadsLatestStableAndComparesVersion(string installed, string tag, bool available)
    {
        using var client = new HttpClient(new GitHubResponse(request =>
        {
            Assert.AreEqual("https://api.github.com/repos/pqminh-4/MinPlayer/releases/latest", request.RequestUri!.AbsoluteUri);
            Assert.AreEqual("application/vnd.github+json", request.Headers.Accept.Single().MediaType);
            Assert.AreEqual("MinPlayer/1.0", request.Headers.UserAgent.ToString());
            return Json(HttpStatusCode.OK, $$"""{"tag_name":"{{tag}}","draft":false,"prerelease":false,"html_url":"https://example.invalid/elsewhere"}""");
        }));

        var result = await new ReleaseCheck(client).CheckAsync(installed, CancellationToken.None);

        Assert.AreEqual(available ? ReleaseCheckStatus.Available : ReleaseCheckStatus.Current, result.Status);
        Assert.AreEqual(available ? $"https://github.com/pqminh-4/MinPlayer/releases/tag/{tag}" : null, result.Page?.AbsoluteUri);
    }

    [TestMethod]
    public async Task ReportsOfflineConnection()
    {
        using var client = new HttpClient(new GitHubResponse(_ => throw new HttpRequestException("DNS không khả dụng")));
        var result = await new ReleaseCheck(client).CheckAsync("1.0.0", CancellationToken.None);
        Assert.AreEqual(ReleaseCheckStatus.Unavailable, result.Status);
        Assert.IsNull(result.Page);
    }

    [TestMethod]
    [DataRow("v1.2.0", true, false)]
    [DataRow("v1.2.0", false, true)]
    [DataRow("v1.2.0-preview.1", false, false)]
    [DataRow("../other", false, false)]
    public async Task RejectsDraftAndPrereleaseData(string tag, bool draft, bool prerelease)
    {
        using var client = new HttpClient(new GitHubResponse(_ => Json(HttpStatusCode.OK, $$"""
            {"tag_name":"{{tag}}","draft":{{draft.ToString().ToLowerInvariant()}},"prerelease":{{prerelease.ToString().ToLowerInvariant()}}}
            """)));
        var result = await new ReleaseCheck(client).CheckAsync("1.0.0", CancellationToken.None);
        Assert.AreEqual(ReleaseCheckStatus.Unavailable, result.Status);
        Assert.IsNull(result.Page);
    }

    [TestMethod]
    public async Task ReportsMissingStableRelease()
    {
        using var client = new HttpClient(new GitHubResponse(_ => Json(HttpStatusCode.NotFound, "{}")));
        var result = await new ReleaseCheck(client).CheckAsync("1.0.0", CancellationToken.None);
        Assert.AreEqual(ReleaseCheckStatus.Unpublished, result.Status);
        Assert.IsNull(result.Page);
    }

    private static HttpResponseMessage Json(HttpStatusCode status, string text) => new(status)
    {
        Content = new StringContent(text, Encoding.UTF8, "application/json")
    };

    private sealed class GitHubResponse(Func<HttpRequestMessage, HttpResponseMessage> response) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken) =>
            Task.FromResult(response(request));
    }
}
