using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using MinPlayer.App.Library;

namespace MinPlayer.App.Music;

internal static class PlaylistFiles
{
    public static (IReadOnlyList<string> Paths, int Skipped) Import(string path)
    {
        var folder = Path.GetDirectoryName(Path.GetFullPath(path))!;
        var tracks = new List<string>();
        var skipped = 0;
        foreach (var entry in File.ReadLines(path, new UTF8Encoding(false, true)))
        {
            var line = entry.Trim();
            if (line.Length == 0 || line.StartsWith('#')) continue;
            if (ResolveLocalTrack(line, folder) is { } track)
                tracks.Add(track);
            else
                skipped++;
        }
        return (tracks, skipped);
    }

    private static string? ResolveLocalTrack(string entry, string folder)
    {
        try
        {
            if (!Path.IsPathFullyQualified(entry) && Uri.TryCreate(entry, UriKind.Absolute, out var uri))
            {
                if (!uri.IsFile || uri.IsUnc) return null;
                entry = uri.LocalPath;
            }
            if (entry.StartsWith("\\\\", StringComparison.Ordinal) || entry.StartsWith("//", StringComparison.Ordinal)) return null;
            var path = Path.GetFullPath(entry, folder);
            return MediaFiles.KindOf(path) == MediaKind.Music && File.Exists(path) ? path : null;
        }
        catch (Exception error) when (error is ArgumentException or NotSupportedException or IOException) { return null; }
    }

    public static void Export(string path, IEnumerable<MediaItem> tracks)
    {
        path = Path.GetFullPath(path);
        var folder = Path.GetDirectoryName(path)!;
        var temporary = Path.Combine(folder, $".minplayer-{Guid.NewGuid():N}.tmp");
        try
        {
            using (var writer = new StreamWriter(temporary, append: false, new UTF8Encoding(false)))
            {
                writer.WriteLine("#EXTM3U");
                foreach (var item in tracks)
                {
                    writer.WriteLine($"#EXTINF:{item.DurationMs / 1000},{item.Title.Replace('\r', ' ').Replace('\n', ' ')}");
                    var relative = Path.GetRelativePath(folder, item.Path);
                    // Một tên tệp bắt đầu bằng # cần tiền tố để trình đọc không hiểu nhầm là thẻ M3U8.
                    writer.WriteLine(relative.StartsWith('#') ? $".{Path.DirectorySeparatorChar}{relative}" : relative);
                }
            }
            // Hoàn tất nội dung trước khi thay bản xuất cũ.
            File.Move(temporary, path, overwrite: true);
        }
        finally { File.Delete(temporary); }
    }
}

internal sealed record LyricLine(long TimeMs, string Text)
{
    public string TimeLabel => TimeSpan.FromMilliseconds(TimeMs).ToString(@"mm\:ss");
    public override string ToString() => Text;
}

internal static partial class Lyrics
{
    [GeneratedRegex(@"\[(\d{1,4}):([0-5]?\d)(?:[.:](\d{1,3}))?\]")]
    private static partial Regex Timestamp();
    [GeneratedRegex(@"^\[offset:([+-]?\d+)\]$", RegexOptions.IgnoreCase)]
    private static partial Regex OffsetTag();

    public static IReadOnlyList<LyricLine> Load(string path)
    {
        var file = new FileInfo(path);
        if (!file.Exists || file.Length > 2_000_000) return [];
        var lines = new List<LyricLine>();
        long offset = 0;
        foreach (var text in File.ReadLines(path, new UTF8Encoding(false, true)))
        {
            var offsetTag = OffsetTag().Match(text.Trim());
            if (offsetTag.Success && int.TryParse(offsetTag.Groups[1].Value, out var milliseconds))
            {
                offset = milliseconds;
                continue;
            }
            var tags = Timestamp().Matches(text);
            if (tags.Count == 0) continue;
            var last = tags[^1];
            var words = text[(last.Index + last.Length)..].Trim();
            foreach (Match stamp in tags)
            {
                var minutes = int.Parse(stamp.Groups[1].Value, CultureInfo.InvariantCulture);
                var seconds = int.Parse(stamp.Groups[2].Value, CultureInfo.InvariantCulture);
                var fraction = stamp.Groups[3].Value.PadRight(3, '0');
                lines.Add(new(minutes * 60_000L + seconds * 1_000L + int.Parse(fraction, CultureInfo.InvariantCulture), words));
            }
        }
        return lines.Select(line => line with { TimeMs = Math.Max(0, line.TimeMs + offset) })
            .OrderBy(line => line.TimeMs).GroupBy(line => line.TimeMs)
            .Select(group => new LyricLine(group.Key, string.Join(" / ", group.Select(line => line.Text).Distinct())))
            .ToList();
    }

    public static LyricLine? At(IReadOnlyList<LyricLine> lines, long time)
    {
        var low = 0;
        var high = lines.Count;
        while (low < high)
        {
            var middle = (low + high) / 2;
            if (lines[middle].TimeMs <= time) low = middle + 1;
            else high = middle;
        }
        return low > 0 ? lines[low - 1] : null;
    }
}
