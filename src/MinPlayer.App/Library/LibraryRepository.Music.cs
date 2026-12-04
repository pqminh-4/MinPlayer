using System.Text.Json;
using Microsoft.Data.Sqlite;
using MinPlayer.App.Music;

namespace MinPlayer.App.Library;

internal sealed record PlaylistSummary(long Id, string Name, int Count)
{
    public string CountLabel => $"{Count:N0} bài hát";
    public override string ToString() => Name;
}

internal sealed record PlaylistTrack(long EntryId, MediaItem Track)
{
    public string Title => Track.Title;
    public string Artist => Track.Artist;
    public string Duration => Track.DurationLabel;
    public override string ToString() => Title;
}

internal sealed record MusicHistory(MediaItem Track, long PlayedAt)
{
    public string TimeLabel => new DateTime(PlayedAt, DateTimeKind.Utc).ToLocalTime().ToString("dd/MM/yyyy HH:mm");
}

internal sealed partial class LibraryRepository
{
    private static void MigrateMusic(SqliteConnection connection, SqliteTransaction transaction)
    {
        using var migration = Command(connection, """
            CREATE TABLE playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
            CREATE TABLE playlist_entries (id INTEGER PRIMARY KEY, playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                track_id INTEGER NOT NULL REFERENCES media(id), position INTEGER NOT NULL);
            CREATE INDEX playlist_entries_order ON playlist_entries(playlist_id, position, id);
            CREATE TABLE favorites (track_id INTEGER PRIMARY KEY REFERENCES media(id), added INTEGER NOT NULL);
            CREATE TABLE music_history (id INTEGER PRIMARY KEY, track_id INTEGER NOT NULL REFERENCES media(id), played_at INTEGER NOT NULL);
            CREATE TABLE music_queue (slot TEXT PRIMARY KEY, track_id INTEGER NOT NULL REFERENCES media(id), position INTEGER NOT NULL);
            CREATE TABLE music_preferences (id INTEGER PRIMARY KEY CHECK(id=1), value TEXT NOT NULL);
            PRAGMA user_version=2;
            """, transaction);
        migration.ExecuteNonQuery();
    }

    private static void MergeMusicReferences(SqliteConnection connection, SqliteTransaction transaction, long id, string pathKey)
    {
        // Chuyển các tham chiếu trước khi hợp nhất mục trùng đường dẫn, giữ nguyên ID của mục được định vị lại.
        using var command = Command(connection, """
            UPDATE playlist_entries SET track_id=$id WHERE track_id=(SELECT id FROM media WHERE path_key=$key AND id<>$id);
            UPDATE music_queue SET track_id=$id WHERE track_id=(SELECT id FROM media WHERE path_key=$key AND id<>$id);
            UPDATE music_history SET track_id=$id WHERE track_id=(SELECT id FROM media WHERE path_key=$key AND id<>$id);
            INSERT INTO favorites(track_id,added)
                SELECT $id, added FROM favorites WHERE track_id=(SELECT id FROM media WHERE path_key=$key AND id<>$id)
                ON CONFLICT(track_id) DO UPDATE SET added=max(added,excluded.added);
            DELETE FROM favorites WHERE track_id=(SELECT id FROM media WHERE path_key=$key AND id<>$id);
            """, transaction);
        command.Parameters.AddWithValue("$id", id);
        command.Parameters.AddWithValue("$key", pathKey);
        command.ExecuteNonQuery();
    }

    public MediaItem? FindTrack(long id)
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns} FROM media m WHERE m.id=$id AND m.kind=0;");
        command.Parameters.AddWithValue("$id", id);
        return ReadItems(command).SingleOrDefault();
    }

    public IReadOnlyList<PlaylistSummary> Playlists()
    {
        using var connection = Open();
        using var command = Command(connection, """
            SELECT p.id,p.name,count(e.id) FROM playlists p LEFT JOIN playlist_entries e ON e.playlist_id=p.id
            GROUP BY p.id ORDER BY p.name COLLATE NOCASE,p.id;
            """);
        using var reader = command.ExecuteReader();
        var rows = new List<PlaylistSummary>();
        while (reader.Read()) rows.Add(new(reader.GetInt64(0), reader.GetString(1), reader.GetInt32(2)));
        return rows;
    }

    public long CreatePlaylist(string name, IEnumerable<long>? tracks = null)
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        using var insert = Command(connection, "INSERT INTO playlists(name) VALUES($name) RETURNING id;", transaction);
        insert.Parameters.AddWithValue("$name", name.Trim());
        var id = (long)insert.ExecuteScalar()!;
        if (tracks is not null) AppendTracks(connection, transaction, id, tracks);
        transaction.Commit();
        return id;
    }

    public void RenamePlaylist(long id, string name) => ExecuteMusic("UPDATE playlists SET name=$value WHERE id=$id;", id, name.Trim());
    public void DeletePlaylist(long id) => ExecuteMusic("DELETE FROM playlists WHERE id=$id;", id);
    public void RemovePlaylistEntry(long id) => ExecuteMusic("DELETE FROM playlist_entries WHERE id=$id;", id);

    public void AddToPlaylist(long playlist, long track)
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        AppendTracks(connection, transaction, playlist, [track]);
        transaction.Commit();
    }

    private static void AppendTracks(SqliteConnection connection, SqliteTransaction transaction, long playlist, IEnumerable<long> tracks)
    {
        using var maximum = Command(connection, "SELECT coalesce(max(position),-1) FROM playlist_entries WHERE playlist_id=$id;", transaction);
        maximum.Parameters.AddWithValue("$id", playlist);
        var position = (long)maximum.ExecuteScalar()! + 1;
        using var insert = Command(connection, "INSERT INTO playlist_entries(playlist_id,track_id,position) VALUES($playlist,$track,$position);", transaction);
        insert.Parameters.AddWithValue("$playlist", playlist);
        var track = insert.Parameters.Add("$track", SqliteType.Integer);
        var order = insert.Parameters.Add("$position", SqliteType.Integer);
        foreach (var id in tracks)
        {
            track.Value = id;
            order.Value = position++;
            insert.ExecuteNonQuery();
        }
    }

    public IReadOnlyList<PlaylistTrack> TracksInPlaylist(long id)
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns},e.id FROM playlist_entries e JOIN media m ON m.id=e.track_id WHERE e.playlist_id=$id ORDER BY e.position,e.id;");
        command.Parameters.AddWithValue("$id", id);
        using var reader = command.ExecuteReader();
        var rows = new List<PlaylistTrack>();
        while (reader.Read()) rows.Add(new(reader.GetInt64(14), ReadItem(reader)));
        return rows;
    }

    public IReadOnlyList<MediaItem> Favorites()
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns} FROM favorites f JOIN media m ON m.id=f.track_id ORDER BY f.added DESC,m.id;");
        return ReadItems(command);
    }

    public void SetFavorite(long track, bool value) => ExecuteMusic(value ?
        "INSERT OR IGNORE INTO favorites(track_id,added) VALUES($id,$value);" : "DELETE FROM favorites WHERE track_id=$id;", track, DateTime.UtcNow.Ticks);

    public void NoteMusicPlayed(long track)
    {
        using var connection = Open();
        using var command = Command(connection, """
            INSERT INTO music_history(track_id,played_at) VALUES($id,$time);
            DELETE FROM music_history WHERE id<(SELECT id FROM music_history ORDER BY id DESC LIMIT 1 OFFSET 499);
            """);
        command.Parameters.AddWithValue("$id", track);
        command.Parameters.AddWithValue("$time", DateTime.UtcNow.Ticks);
        command.ExecuteNonQuery();
    }

    public IReadOnlyList<MusicHistory> RecentMusic()
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns},h.played_at FROM music_history h JOIN media m ON m.id=h.track_id ORDER BY h.id DESC LIMIT 100;");
        using var reader = command.ExecuteReader();
        var rows = new List<MusicHistory>();
        while (reader.Read()) rows.Add(new(ReadItem(reader), reader.GetInt64(14)));
        return rows;
    }

    public (IReadOnlyList<QueueSong> Queue, MusicPreferences Preferences) RestoreMusic()
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction(deferred: true);
        using var settings = Command(connection, "SELECT value FROM music_preferences WHERE id=1;", transaction);
        var preferences = settings.ExecuteScalar() is string json ? JsonSerializer.Deserialize<MusicPreferences>(json) ?? new() : new();
        var queue = new List<QueueSong>();
        using var items = Command(connection, $"SELECT {Columns},q.slot FROM music_queue q JOIN media m ON m.id=q.track_id ORDER BY q.position;", transaction);
        using (var reader = items.ExecuteReader())
            while (reader.Read()) queue.Add(new(reader.GetString(14), ReadItem(reader)));
        transaction.Commit();
        return (queue, preferences);
    }

    public void SaveMusic(MusicPreferences preferences, IReadOnlyList<QueueSong>? queue = null)
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        using var update = Command(connection, "INSERT INTO music_preferences(id,value) VALUES(1,$value) ON CONFLICT(id) DO UPDATE SET value=excluded.value;", transaction);
        update.Parameters.AddWithValue("$value", JsonSerializer.Serialize(preferences));
        update.ExecuteNonQuery();
        if (queue is not null)
        {
            using var clear = Command(connection, "DELETE FROM music_queue;", transaction);
            clear.ExecuteNonQuery();
            using var insert = Command(connection, "INSERT INTO music_queue(slot,track_id,position) VALUES($slot,$track,$position);", transaction);
            var slot = insert.Parameters.Add("$slot", SqliteType.Text);
            var track = insert.Parameters.Add("$track", SqliteType.Integer);
            var position = insert.Parameters.Add("$position", SqliteType.Integer);
            for (var index = 0; index < queue.Count; index++)
            {
                slot.Value = queue[index].Slot;
                track.Value = queue[index].Track.Id;
                position.Value = index;
                insert.ExecuteNonQuery();
            }
        }
        transaction.Commit();
    }

    private void ExecuteMusic(string sql, long id, object? value = null)
    {
        using var connection = Open();
        using var command = Command(connection, sql);
        command.Parameters.AddWithValue("$id", id);
        command.Parameters.AddWithValue("$value", value ?? DBNull.Value);
        command.ExecuteNonQuery();
    }
}
