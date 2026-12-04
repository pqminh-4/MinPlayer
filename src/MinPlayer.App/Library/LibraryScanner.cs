using System.IO;
using System.Diagnostics;

namespace MinPlayer.App.Library;

internal sealed record ScanStatus(int Visited, int Total, int Issues, string? CurrentPath = null)
{
    public string Label => Total > 0 ? $"Đang quét thư mục cục bộ… {Visited:N0}/{Total:N0} tệp" : "Đang tìm tệp phương tiện…";
}

internal sealed class LibraryScanner(LibraryRepository repository)
{
    private const int BatchSize = 24;

    public async Task<ScanStatus> ScanAsync(IReadOnlyList<string> files, IReadOnlyList<string> folders,
        IProgress<ScanStatus>? progress, CancellationToken token)
    {
        var visited = 0;
        var issues = 0;
        var nextProgress = 0L;
        var batch = new List<MediaItem>(BatchSize);
        using var reader = new MediaMetadataReader(repository.ArtworkDirectory);

        foreach (var file in files.Select(MediaFiles.FullPath).Distinct(StringComparer.OrdinalIgnoreCase))
        {
            token.ThrowIfCancellationRequested();
            await VisitAsync(file, repository.Find(file), files.Count, token).ConfigureAwait(false);
        }
        Flush();

        foreach (var root in folders.Select(MediaFiles.FullPath).Distinct(StringComparer.OrdinalIgnoreCase))
        {
            token.ThrowIfCancellationRequested();
            repository.AddRoot(root);
            var existing = repository.ItemsUnder(root);
            progress?.Report(new ScanStatus(visited, 0, issues, root));

            if (RootIsMissing(root))
            {
                repository.FinishRoot(root, true, existing.Values.Select(item => item.Id));
                issues++;
                continue;
            }

            var (knownPaths, uncertain) = Discover(root, token);
            var total = visited + knownPaths.Count;
            foreach (var path in knownPaths)
            {
                token.ThrowIfCancellationRequested();
                existing.Remove(MediaFiles.PathKey(path), out var old);
                await VisitAsync(path, old, total, token).ConfigureAwait(false);
            }
            Flush();
            token.ThrowIfCancellationRequested();

            // Bảo toàn các mục trong nhánh không đọc được và chỉ ghi trạng thái thiếu sau khi quét xong.
            var missing = existing.Where(pair => !uncertain.Any(prefix => pair.Key.StartsWith(prefix, StringComparison.Ordinal)));
            repository.FinishRoot(root, false, missing.Select(pair => pair.Value.Id));
            issues += uncertain.Count;
        }

        return new ScanStatus(visited, visited, issues);

        async Task VisitAsync(string path, MediaItem? old, int total, CancellationToken cancellationToken)
        {
            if (MediaFiles.KindOf(path) is not { } kind)
                return;

            var file = new FileInfo(path);
            MediaItem item;
            try
            {
                if (old is { IsReady: true } && old.Size == file.Length && old.ModifiedTicks == file.LastWriteTimeUtc.Ticks
                    && (old.Artwork is null || File.Exists(old.Artwork)))
                    item = old;
                else
                {
                    item = await reader.ReadAsync(file, kind, cancellationToken).ConfigureAwait(false);
                    batch.Add(item);
                }
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException)
            {
                issues++;
                if (old is not null && error is FileNotFoundException or DirectoryNotFoundException)
                    batch.Add(old with { Availability = MediaAvailability.Missing });
                visited++;
                ReportProgress(path, total);
                return;
            }

            if (item.RequiresAttention)
                issues++;
            visited++;
            if (batch.Count >= BatchSize)
                Flush();
            ReportProgress(path, total);
        }

        void ReportProgress(string path, int total)
        {
            var timestamp = Stopwatch.GetTimestamp();
            if (timestamp < nextProgress && visited != total)
                return;
            nextProgress = timestamp + Stopwatch.Frequency / 12;
            progress?.Report(new ScanStatus(visited, total, issues, path));
        }

        void Flush()
        {
            if (batch.Count == 0)
                return;
            repository.WriteBatch(batch);
            batch.Clear();
        }
    }

    public async Task<MediaItem?> RelinkAsync(MediaItem source, string path, CancellationToken token)
    {
        path = MediaFiles.FullPath(path);
        if (MediaFiles.KindOf(path) != source.Kind)
            return null;

        using var reader = new MediaMetadataReader(repository.ArtworkDirectory);
        var replacement = await reader.ReadAsync(new FileInfo(path), source.Kind, token).ConfigureAwait(false);
        token.ThrowIfCancellationRequested();
        if (!replacement.IsReady)
            return null;

        repository.Relink(source.Id, replacement);
        return repository.Find(path);
    }

    internal static bool RootIsMissing(string path)
    {
        try { return !File.GetAttributes(path).HasFlag(FileAttributes.Directory); }
        catch (Exception error) when (error is FileNotFoundException or DirectoryNotFoundException or DriveNotFoundException) { return true; }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return false; }
    }

    private static (List<string> Paths, List<string> Uncertain) Discover(string root, CancellationToken token)
    {
        var paths = new List<string>();
        var uncertain = new List<string>();
        var next = new Stack<string>();
        next.Push(root);
        while (next.TryPop(out var directory))
        {
            token.ThrowIfCancellationRequested();
            try
            {
                foreach (var entry in new DirectoryInfo(directory).EnumerateFileSystemInfos())
                {
                    token.ThrowIfCancellationRequested();
                    if (entry.Attributes.HasFlag(FileAttributes.ReparsePoint))
                    {
                        if (entry is DirectoryInfo)
                            uncertain.Add(MediaFiles.FolderPrefix(entry.FullName));
                        continue;
                    }
                    if (entry is DirectoryInfo)
                        next.Push(entry.FullName);
                    else if (MediaFiles.KindOf(entry.FullName) is not null)
                        paths.Add(entry.FullName);
                }
            }
            catch (Exception error) when (error is UnauthorizedAccessException or IOException)
            {
                uncertain.Add(MediaFiles.FolderPrefix(directory));
            }
        }

        return (paths, uncertain);
    }
}
