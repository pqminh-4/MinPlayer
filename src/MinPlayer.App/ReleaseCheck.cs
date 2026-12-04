using System.Net;
using System.Net.Http;
using System.Net.Http.Json;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace MinPlayer.App;

internal enum ReleaseCheckStatus { Current, Available, Unpublished, Unavailable }

internal sealed record ReleaseCheckResult(ReleaseCheckStatus Status, string? Tag = null, Uri? Page = null);

internal sealed class ReleaseCheck(HttpClient client)
{
    private const string Repository = "pqminh-4/MinPlayer";
    private static readonly HttpClient GitHub = new() { Timeout = TimeSpan.FromSeconds(10) };
    internal static ReleaseCheck Default { get; } = new(GitHub);
    internal static string InstalledVersion { get; } = typeof(ReleaseCheck).Assembly
        .GetCustomAttribute<AssemblyInformationalVersionAttribute>()!.InformationalVersion.Split('+', 2)[0];

    internal async Task<ReleaseCheckResult> CheckAsync(string installedVersion, CancellationToken cancellationToken)
    {
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, $"https://api.github.com/repos/{Repository}/releases/latest");
            request.Headers.UserAgent.ParseAdd("MinPlayer/1.0");
            request.Headers.Accept.ParseAdd("application/vnd.github+json");
            request.Headers.Add("X-GitHub-Api-Version", "2026-03-10");
            using var response = await client.SendAsync(request, cancellationToken).ConfigureAwait(false);
            if (response.StatusCode == HttpStatusCode.NotFound) return new(ReleaseCheckStatus.Unpublished);
            if (!response.IsSuccessStatusCode) return new(ReleaseCheckStatus.Unavailable);

            var release = await response.Content.ReadFromJsonAsync<GitHubRelease>(cancellationToken: cancellationToken).ConfigureAwait(false);
            if (release is not { Draft: false, Prerelease: false, Tag: { } tag } ||
                !TryParseCoreVersion(tag, out var latest) ||
                !TryParseCoreVersion(installedVersion.Split('-', 2)[0], out var installed))
                return new(ReleaseCheckStatus.Unavailable);

            if (latest < installed || (latest == installed && !installedVersion.Contains('-')))
                return new(ReleaseCheckStatus.Current);

            // Dùng trang của đúng kho và tag đã xác minh kiểu phiên bản.
            return new(ReleaseCheckStatus.Available, tag, new Uri($"https://github.com/{Repository}/releases/tag/{tag}"));
        }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
        {
            return new(ReleaseCheckStatus.Unavailable);
        }
        catch (Exception error) when (error is HttpRequestException or JsonException)
        {
            return new(ReleaseCheckStatus.Unavailable);
        }
    }

    private static bool TryParseCoreVersion(string text, out Version? version)
    {
        var core = text.StartsWith('v') ? text[1..] : text;
        return Version.TryParse(core, out version) && version is { Build: >= 0, Revision: -1 } && version.ToString() == core;
    }

    private sealed record GitHubRelease(
        [property: JsonPropertyName("tag_name")] string? Tag,
        [property: JsonPropertyName("draft")] bool Draft,
        [property: JsonPropertyName("prerelease")] bool Prerelease);
}
