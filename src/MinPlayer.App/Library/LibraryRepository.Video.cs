using Microsoft.Data.Sqlite;

namespace MinPlayer.App.Library;

internal sealed record WatchingFilm(MediaItem Item, long ElapsedMs, long DurationMs)
{
    public double Percent => Math.Clamp(100.0 * ElapsedMs / DurationMs, 0, 100);
    public string Position => TimeSpan.FromMilliseconds(ElapsedMs).ToString(ElapsedMs >= 3_600_000 ? @"h\:mm\:ss" : @"m\:ss");
    public override string ToString() => Item.Title;
}

internal sealed partial class LibraryRepository
{
    private static void MigrateVideo(SqliteConnection connection, SqliteTransaction transaction)
    {
        using var command = Command(connection, """
            CREATE TABLE video_progress (
                media_id INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE,
                elapsed_ms INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                updated_utc INTEGER NOT NULL
            );
            CREATE INDEX video_progress_latest ON video_progress(updated_utc DESC);
            PRAGMA user_version=3;
            """, transaction);
        command.ExecuteNonQuery();
    }

    public long ResumePosition(string path)
    {
        using var connection = Open();
        using var command = Command(connection, """
            SELECT p.elapsed_ms FROM video_progress p JOIN media m ON m.id=p.media_id WHERE m.path_key=$key;
            """);
        command.Parameters.AddWithValue("$key", MediaFiles.PathKey(path));
        return command.ExecuteScalar() is long elapsed ? elapsed : 0;
    }

    public void SaveVideoProgress(string path, long elapsed, long duration)
    {
        if (duration <= 0) return;
        using var connection = Open();
        var completed = elapsed < 1000 || duration - elapsed <= Math.Min(3000, duration / 20);
        using var command = Command(connection, completed
            ? "DELETE FROM video_progress WHERE media_id=(SELECT id FROM media WHERE path_key=$key);"
            : """
              INSERT INTO video_progress(media_id, elapsed_ms, duration_ms, updated_utc)
              SELECT id, $elapsed, $duration, $updated FROM media WHERE path_key=$key AND kind=$kind
              ON CONFLICT(media_id) DO UPDATE SET elapsed_ms=excluded.elapsed_ms,
                duration_ms=excluded.duration_ms, updated_utc=excluded.updated_utc;
              """);
        command.Parameters.AddWithValue("$key", MediaFiles.PathKey(path));
        if (!completed)
        {
            command.Parameters.AddWithValue("$kind", (int)MediaKind.Film);
            command.Parameters.AddWithValue("$elapsed", elapsed);
            command.Parameters.AddWithValue("$duration", duration);
            command.Parameters.AddWithValue("$updated", DateTime.UtcNow.Ticks);
        }
        command.ExecuteNonQuery();
    }

    public IReadOnlyList<WatchingFilm> ContinueWatching()
    {
        using var connection = Open();
        using var command = Command(connection, $"""
            SELECT {Columns}, p.elapsed_ms, p.duration_ms
            FROM video_progress p JOIN media m ON m.id=p.media_id
            WHERE m.kind=$kind ORDER BY p.updated_utc DESC LIMIT 3;
            """);
        command.Parameters.AddWithValue("$kind", (int)MediaKind.Film);
        using var reader = command.ExecuteReader();
        var result = new List<WatchingFilm>();
        while (reader.Read())
            result.Add(new WatchingFilm(ReadItem(reader), reader.GetInt64(14), reader.GetInt64(15)));
        return result;
    }

    private static void MergeVideoProgress(SqliteConnection connection, SqliteTransaction transaction, long id, string key)
    {
        // Khi định vị lại tệp đã có trong thư viện, giữ vị trí được cập nhật gần nhất.
        using var command = Command(connection, """
            INSERT INTO video_progress(media_id, elapsed_ms, duration_ms, updated_utc)
            SELECT $id, p.elapsed_ms, p.duration_ms, p.updated_utc
            FROM video_progress p JOIN media m ON m.id=p.media_id WHERE m.path_key=$key AND m.id<>$id
            ON CONFLICT(media_id) DO UPDATE SET elapsed_ms=excluded.elapsed_ms,
                duration_ms=excluded.duration_ms, updated_utc=excluded.updated_utc
            WHERE excluded.updated_utc > video_progress.updated_utc;
            """, transaction);
        command.Parameters.AddWithValue("$id", id);
        command.Parameters.AddWithValue("$key", key);
        command.ExecuteNonQuery();
    }
}
