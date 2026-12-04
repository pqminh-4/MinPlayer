using System.IO;
using Microsoft.Data.Sqlite;

namespace MinPlayer.App.Library;

internal sealed partial class LibraryRepository
{
    private const string Columns = "m.id, m.path, m.kind, m.title, m.artist, m.album, m.duration_ms, m.size, m.modified, m.width, m.height, m.artwork, m.availability, m.last_opened";
    private const string Upsert = """
        INSERT INTO media (path, path_key, folder_key, kind, title, artist, album, title_key, artist_key, album_key,
                           file_key, format, duration_ms, size, modified, width, height, artwork, availability)
        VALUES ($path, $path_key, $folder_key, $kind, $title, $artist, $album, $title_key, $artist_key, $album_key,
                $file_key, $format, $duration_ms, $size, $modified, $width, $height, $artwork, $availability)
        ON CONFLICT(path_key) DO UPDATE SET path=excluded.path, folder_key=excluded.folder_key, kind=excluded.kind,
            title=excluded.title, artist=excluded.artist, album=excluded.album,
            title_key=excluded.title_key, artist_key=excluded.artist_key, album_key=excluded.album_key, file_key=excluded.file_key,
            format=excluded.format, duration_ms=excluded.duration_ms, size=excluded.size, modified=excluded.modified,
            width=excluded.width, height=excluded.height, artwork=excluded.artwork, availability=excluded.availability;
        """;
    private readonly string _connectionString;

    public LibraryRepository(string dataDirectory)
    {
        Directory.CreateDirectory(dataDirectory);
        ArtworkDirectory = Path.Combine(dataDirectory, "Artwork");
        Directory.CreateDirectory(ArtworkDirectory);
        _connectionString = new SqliteConnectionStringBuilder
        {
            DataSource = Path.Combine(dataDirectory, "library.db"), DefaultTimeout = 5, ForeignKeys = true
        }.ToString();

        using var connection = Open();
        using var wal = Command(connection, "PRAGMA journal_mode=WAL;");
        wal.ExecuteScalar();
        using var transaction = connection.BeginTransaction();
        using var version = Command(connection, "PRAGMA user_version;", transaction);
        var currentVersion = Convert.ToInt32(version.ExecuteScalar());
        if (currentVersion == 0)
        {
            using var migration = Command(connection, """
                CREATE TABLE roots (path_key TEXT PRIMARY KEY, path TEXT NOT NULL, missing INTEGER NOT NULL DEFAULT 0);
                CREATE TABLE media (
                    id INTEGER PRIMARY KEY, path TEXT NOT NULL, path_key TEXT NOT NULL UNIQUE, folder_key TEXT NOT NULL,
                    kind INTEGER NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL,
                    title_key TEXT NOT NULL, artist_key TEXT NOT NULL, album_key TEXT NOT NULL, file_key TEXT NOT NULL,
                    format TEXT NOT NULL, duration_ms INTEGER NOT NULL, size INTEGER NOT NULL, modified INTEGER NOT NULL,
                    width INTEGER NOT NULL, height INTEGER NOT NULL, artwork TEXT, availability INTEGER NOT NULL, last_opened INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX media_kind_title ON media(kind, title_key, id);
                CREATE INDEX media_recent ON media(last_opened DESC) WHERE last_opened > 0;
                CREATE VIRTUAL TABLE media_fts USING fts5(title_key, artist_key, album_key, file_key, content='media', content_rowid='id');
                CREATE TRIGGER media_insert AFTER INSERT ON media BEGIN
                    INSERT INTO media_fts(rowid,title_key,artist_key,album_key,file_key)
                    VALUES (new.id,new.title_key,new.artist_key,new.album_key,new.file_key);
                END;
                CREATE TRIGGER media_remove AFTER DELETE ON media BEGIN
                    INSERT INTO media_fts(media_fts,rowid,title_key,artist_key,album_key,file_key)
                    VALUES ('delete',old.id,old.title_key,old.artist_key,old.album_key,old.file_key);
                END;
                CREATE TRIGGER media_reindex AFTER UPDATE OF title_key,artist_key,album_key,file_key ON media
                WHEN old.title_key != new.title_key OR old.artist_key != new.artist_key OR old.album_key != new.album_key OR old.file_key != new.file_key BEGIN
                    INSERT INTO media_fts(media_fts,rowid,title_key,artist_key,album_key,file_key)
                    VALUES ('delete',old.id,old.title_key,old.artist_key,old.album_key,old.file_key);
                    INSERT INTO media_fts(rowid,title_key,artist_key,album_key,file_key)
                    VALUES (new.id,new.title_key,new.artist_key,new.album_key,new.file_key);
                END;
                PRAGMA user_version=1;
                """, transaction);
            migration.ExecuteNonQuery();
        }
        if (currentVersion < 2)
            MigrateMusic(connection, transaction);
        if (currentVersion < 3)
            MigrateVideo(connection, transaction);
        transaction.Commit();
    }

    public string ArtworkDirectory { get; }

    public IReadOnlyList<LibraryRoot> Roots()
    {
        using var connection = Open();
        using var command = Command(connection, "SELECT path, missing FROM roots ORDER BY path_key;");
        using var reader = command.ExecuteReader();
        var roots = new List<LibraryRoot>();
        while (reader.Read())
            roots.Add(new LibraryRoot(reader.GetString(0), reader.GetBoolean(1)));
        return roots;
    }

    public void AddRoot(string path)
    {
        using var connection = Open();
        using var command = Command(connection, "INSERT OR IGNORE INTO roots (path_key,path) VALUES ($key,$path);");
        command.Parameters.AddWithValue("$key", MediaFiles.PathKey(path));
        command.Parameters.AddWithValue("$path", path);
        command.ExecuteNonQuery();
    }

    public Dictionary<string, MediaItem> ItemsUnder(string path)
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns} FROM media m WHERE substr(m.path_key, 1, length($prefix))=$prefix;");
        command.Parameters.AddWithValue("$prefix", MediaFiles.FolderPrefix(path));
        return ReadItems(command).ToDictionary(item => MediaFiles.PathKey(item.Path), StringComparer.Ordinal);
    }

    public MediaItem? Find(string path)
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns} FROM media m WHERE m.path_key=$key;");
        command.Parameters.AddWithValue("$key", MediaFiles.PathKey(path));
        return ReadItems(command).SingleOrDefault();
    }

    public void WriteBatch(IEnumerable<MediaItem> items)
    {
        // Ghi theo lô để chỉ khóa cơ sở dữ liệu trong lúc cập nhật, sau khi đã đọc xong tệp.
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        using var command = Command(connection, Upsert, transaction);
        foreach (var item in items)
        {
            command.Parameters.Clear();
            BindItem(command, item);
            command.ExecuteNonQuery();
        }
        transaction.Commit();
    }

    public void FinishRoot(string path, bool missing, IEnumerable<long> missingIds)
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        using var update = Command(connection, "UPDATE roots SET missing=$missing WHERE path_key=$key;", transaction);
        update.Parameters.AddWithValue("$key", MediaFiles.PathKey(path));
        update.Parameters.AddWithValue("$missing", missing);
        update.ExecuteNonQuery();
        using var mark = Command(connection, "UPDATE media SET availability=$state WHERE id=$id;", transaction);
        mark.Parameters.AddWithValue("$state", (int)MediaAvailability.Missing);
        var id = mark.Parameters.Add("$id", SqliteType.Integer);
        foreach (var missingId in missingIds)
        {
            id.Value = missingId;
            mark.ExecuteNonQuery();
        }
        transaction.Commit();
    }

    public void MarkMissing(long id)
    {
        using var connection = Open();
        using var command = Command(connection, "UPDATE media SET availability=$state WHERE id=$id;");
        command.Parameters.AddWithValue("$state", (int)MediaAvailability.Missing);
        command.Parameters.AddWithValue("$id", id);
        command.ExecuteNonQuery();
    }

    public void MarkOpened(long id)
    {
        using var connection = Open();
        using var command = Command(connection, "UPDATE media SET last_opened=$opened WHERE id=$id;");
        command.Parameters.AddWithValue("$opened", DateTime.UtcNow.Ticks);
        command.Parameters.AddWithValue("$id", id);
        command.ExecuteNonQuery();
    }

    public void Relink(long id, MediaItem replacement)
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        var key = MediaFiles.PathKey(replacement.Path);
        MergeMusicReferences(connection, transaction, id, key);
        MergeVideoProgress(connection, transaction, id, key);
        // Giữ ID và lần mở gần nhất của mục cũ, kể cả khi đường dẫn mới đã được quét.
        using var merge = Command(connection, """
            UPDATE media SET last_opened=max(last_opened, coalesce((SELECT last_opened FROM media WHERE path_key=$key), 0)) WHERE id=$id;
            DELETE FROM media WHERE path_key=$key AND id<>$id;
            UPDATE media SET path_key=$key WHERE id=$id;
            """, transaction);
        merge.Parameters.AddWithValue("$key", MediaFiles.PathKey(replacement.Path));
        merge.Parameters.AddWithValue("$id", id);
        merge.ExecuteNonQuery();
        using var update = Command(connection, Upsert, transaction);
        BindItem(update, replacement);
        update.ExecuteNonQuery();
        transaction.Commit();
    }

    public IReadOnlyList<MediaItem> Recent()
    {
        using var connection = Open();
        using var command = Command(connection, $"SELECT {Columns} FROM media m WHERE m.last_opened>0 ORDER BY m.last_opened DESC LIMIT 8;");
        return ReadItems(command);
    }

    public LibraryResults Search(LibraryQuery query)
    {
        var tokens = MediaFiles.NormalizeText(query.Search).Split(' ', StringSplitOptions.RemoveEmptyEntries).Take(16);
        var match = string.Join(" AND ", tokens.Select(token => $"\"{token}\"*"));
        var table = match.Length > 0 ? "media_fts JOIN media m ON m.id=media_fts.rowid" : "media m";
        var conditions = "m.kind=$kind";
        if (match.Length > 0)
            conditions += " AND media_fts MATCH $match";
        conditions += query.Filter switch
        {
            "Ready" => " AND m.availability=0",
            "Issues" => " AND m.availability<>0",
            "4K" => " AND m.width>=3840",
            "MP4" or "MKV" or "WEBM" => " AND m.format=$filter",
            "Album" when query.GroupValue is not null => " AND m.album_key=$group",
            "Artist" when query.GroupValue is not null => " AND m.artist_key=$group",
            "Folder" when query.GroupValue is not null => " AND m.folder_key=$group",
            _ => string.Empty
        };
        var order = query.Sort switch
        {
            LibrarySort.Newest => "m.modified DESC,m.id",
            LibrarySort.Duration => "m.duration_ms DESC,m.title_key,m.id",
            _ => "m.title_key,m.id"
        };

        using var connection = Open();
        using var transaction = connection.BeginTransaction(deferred: true);
        using var count = Command(connection, $"SELECT count(*) FROM {table} WHERE {conditions};", transaction);
        BindQuery(count);
        var total = Convert.ToInt32(count.ExecuteScalar());
        using var rows = Command(connection, $"SELECT {Columns} FROM {table} WHERE {conditions} ORDER BY {order} LIMIT $limit OFFSET $offset;", transaction);
        BindQuery(rows);
        rows.Parameters.AddWithValue("$limit", query.Limit);
        rows.Parameters.AddWithValue("$offset", query.Offset);
        var result = new LibraryResults(ReadItems(rows), total);
        transaction.Commit();
        return result;

        void BindQuery(SqliteCommand command)
        {
            command.Parameters.AddWithValue("$kind", (int)query.Kind);
            command.Parameters.AddWithValue("$match", match);
            command.Parameters.AddWithValue("$filter", query.Filter);
            var group = query.GroupValue;
            command.Parameters.AddWithValue("$group", group is null ? "" : query.Filter == "Folder" ? MediaFiles.PathKey(group) : MediaFiles.NormalizeText(group));
        }
    }

    public IReadOnlyList<string> Groups(MediaKind kind, string filter)
    {
        var column = filter switch { "Album" => "album", "Artist" => "artist", "Folder" => "path", _ => null };
        if (column is null)
            return [];
        using var connection = Open();
        using var command = Command(connection, $"SELECT DISTINCT {column} FROM media WHERE kind=$kind AND {column}<>'';");
        command.Parameters.AddWithValue("$kind", (int)kind);
        using var reader = command.ExecuteReader();
        var groups = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        while (reader.Read())
        {
            var value = reader.GetString(0);
            if (filter == "Folder")
                value = Path.GetDirectoryName(value) ?? value;
            groups.Add(value);
        }
        return groups.Order(StringComparer.CurrentCultureIgnoreCase).ToList();
    }

    private SqliteConnection Open()
    {
        var connection = new SqliteConnection(_connectionString);
        connection.Open();
        return connection;
    }

    private static SqliteCommand Command(SqliteConnection connection, string sql, SqliteTransaction? transaction = null)
    {
        var command = connection.CreateCommand();
        command.CommandText = sql;
        command.Transaction = transaction;
        return command;
    }

    private static List<MediaItem> ReadItems(SqliteCommand command)
    {
        using var reader = command.ExecuteReader();
        var items = new List<MediaItem>();
        while (reader.Read())
            items.Add(ReadItem(reader));
        return items;
    }

    private static MediaItem ReadItem(SqliteDataReader reader) => new(reader.GetInt64(0), reader.GetString(1),
        (MediaKind)reader.GetInt32(2), reader.GetString(3), reader.GetString(4), reader.GetString(5),
        reader.GetInt64(6), reader.GetInt64(7), reader.GetInt64(8), reader.GetInt32(9), reader.GetInt32(10),
        reader.IsDBNull(11) ? null : reader.GetString(11), (MediaAvailability)reader.GetInt32(12), reader.GetInt64(13));

    private static void BindItem(SqliteCommand command, MediaItem item)
    {
        var data = command.Parameters;
        data.AddWithValue("$path", item.Path);
        data.AddWithValue("$path_key", MediaFiles.PathKey(item.Path));
        data.AddWithValue("$folder_key", MediaFiles.PathKey(item.Folder));
        data.AddWithValue("$kind", (int)item.Kind);
        data.AddWithValue("$title", item.Title);
        data.AddWithValue("$artist", item.Artist);
        data.AddWithValue("$album", item.Album);
        data.AddWithValue("$title_key", MediaFiles.NormalizeText(item.Title));
        data.AddWithValue("$artist_key", MediaFiles.NormalizeText(item.Artist));
        data.AddWithValue("$album_key", MediaFiles.NormalizeText(item.Album));
        data.AddWithValue("$file_key", MediaFiles.NormalizeText(Path.GetFileName(item.Path)));
        data.AddWithValue("$format", item.Format);
        data.AddWithValue("$duration_ms", item.DurationMs);
        data.AddWithValue("$size", item.Size);
        data.AddWithValue("$modified", item.ModifiedTicks);
        data.AddWithValue("$width", item.Width);
        data.AddWithValue("$height", item.Height);
        data.AddWithValue("$artwork", (object?)item.Artwork ?? DBNull.Value);
        data.AddWithValue("$availability", (int)item.Availability);
    }
}
