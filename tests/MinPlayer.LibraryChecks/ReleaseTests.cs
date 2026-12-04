using System.IO;
using Microsoft.Data.Sqlite;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using MinPlayer.App;
using MinPlayer.App.Library;

[assembly: DoNotParallelize]

[TestClass]
public sealed class ReleaseTests
{
    [TestMethod]
    public void HomeShuffleUsesReadyMusicOnly()
    {
        var directory = Directory.CreateTempSubdirectory("minplayer-release-");
        try
        {
            // Bộ đếm ở Trang chủ và hàng đợi phát ngẫu nhiên dùng cùng điều kiện sẵn sàng.
            var repository = new LibraryRepository(directory.FullName);
            var ready = Item(directory, "Âm thanh.mp3", MediaKind.Music, MediaAvailability.Ready);
            var missing = Item(directory, "Tệp thiếu.mp3", MediaKind.Music, MediaAvailability.Missing);
            var film = Item(directory, "Bắc Cực.mkv", MediaKind.Film, MediaAvailability.Ready);
            repository.WriteBatch([ready, missing, film]);
            var query = new LibraryQuery(MediaKind.Music, "", "Ready", LibrarySort.Title, Limit: 0);
            Assert.AreEqual(1, repository.Search(query).Total);
            Assert.AreEqual(ready.Path, repository.Search(query with { Limit = -1 }).Items.Single().Path);
        }
        finally
        {
            SqliteConnection.ClearAllPools();
            directory.Delete(recursive: true);
        }
    }

    [TestMethod]
    [DataRow("https://media.example/video.m3u8?quality=hd", true)]
    [DataRow("http://media.example/video.mp4", true)]
    [DataRow("file:///C:/video.mp4", false)]
    [DataRow("https://login:password@media.example/video.mp4", false)]
    public void AddressValidationAcceptsDirectHttpSources(string address, bool allowed)
    {
        Assert.AreEqual(allowed, PlaybackSession.ReadStreamAddress(address) is not null);
    }

    private static MediaItem Item(DirectoryInfo location, string name, MediaKind kind, MediaAvailability availability) =>
        new(0, Path.Combine(location.FullName, name), kind, name, "", "", 10000, 1024, 0, 0, 0, null, availability);
}
