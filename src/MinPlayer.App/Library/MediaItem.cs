using System.Globalization;
using System.IO;
using System.Text;

namespace MinPlayer.App.Library;

internal enum MediaKind { Music, Film }
internal enum MediaAvailability { Ready, Missing, Unreadable }
internal enum LibrarySort { Title, Newest, Duration }

internal sealed record MediaItem(long Id, string Path, MediaKind Kind, string Title, string Artist, string Album,
    long DurationMs, long Size, long ModifiedTicks, int Width, int Height, string? Artwork,
    MediaAvailability Availability, long LastOpened = 0)
{
    public string Format => System.IO.Path.GetExtension(Path).TrimStart('.').ToUpperInvariant();
    public string Folder => System.IO.Path.GetDirectoryName(Path) ?? string.Empty;
    public string DurationLabel => DurationMs > 0
        ? TimeSpan.FromMilliseconds(DurationMs).ToString(DurationMs >= 3_600_000 ? @"hh\:mm\:ss" : @"mm\:ss") : "—";
    public string Detail => Width > 0 ? $"{Width} × {Height} · {Format}" : Format;
    public string SizeLabel => Size >= 1L << 30 ? $"{Size / (double)(1L << 30):0.0} GB" : $"{Size / (double)(1L << 20):0.0} MB";
    public bool IsReady => Availability == MediaAvailability.Ready;
    public bool RequiresAttention => !IsReady;
    public string IssueLabel => Availability == MediaAvailability.Missing ? "Không tìm thấy tệp" : "Không thể đọc tệp";
    public string ActionLabel => IsReady ? "Phát" : "Định vị lại";
    public string ActionName => $"{ActionLabel} {Title}";
    public override string ToString() => Title;
}

internal sealed record LibraryRoot(string Path, bool IsMissing)
{
    public string Status => IsMissing ? "Thư mục ngoại tuyến" : "Thư mục đã thêm";
}

internal sealed record LibraryQuery(MediaKind Kind, string Search, string Filter, LibrarySort Sort,
    int Offset = 0, int Limit = 48, string? GroupValue = null);
internal sealed record LibraryResults(IReadOnlyList<MediaItem> Items, int Total);

internal static class MediaFiles
{
    public const string Patterns = "*.mp3;*.flac;*.wav;*.m4a;*.aac;*.ogg;*.opus;*.mp4;*.mkv;*.webm";

    public static MediaKind? KindOf(string path) => Path.GetExtension(path).ToLowerInvariant() switch
    {
        ".mp3" or ".flac" or ".wav" or ".m4a" or ".aac" or ".ogg" or ".opus" => MediaKind.Music,
        ".mp4" or ".mkv" or ".webm" => MediaKind.Film,
        _ => null
    };

    public static string FullPath(string path) => Path.TrimEndingDirectorySeparator(Path.GetFullPath(path));
    public static string PathKey(string path) => FullPath(path).ToUpperInvariant();
    public static string FolderPrefix(string path)
    {
        var key = PathKey(path);
        return Path.EndsInDirectorySeparator(key) ? key : key + Path.DirectorySeparatorChar;
    }

    public static string NormalizeText(string text)
    {
        // Bỏ dấu tổ hợp và ánh xạ riêng đ để truy vấn tiếng Việt có dấu và không dấu cùng khớp.
        var normalized = new StringBuilder(text.Length);
        foreach (var symbol in text.ToLowerInvariant().Normalize(NormalizationForm.FormD).EnumerateRunes())
        {
            if (Rune.GetUnicodeCategory(symbol) is UnicodeCategory.NonSpacingMark or UnicodeCategory.SpacingCombiningMark or UnicodeCategory.EnclosingMark)
                continue;

            if (symbol.Value == 'đ')
                normalized.Append('d');
            else if (Rune.IsLetterOrDigit(symbol))
                normalized.Append(symbol.ToString());
            else if (normalized.Length > 0 && normalized[^1] != ' ')
                normalized.Append(' ');
        }

        return normalized.ToString().TrimEnd();
    }
}
