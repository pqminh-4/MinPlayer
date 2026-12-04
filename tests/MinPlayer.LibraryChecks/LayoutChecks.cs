using System.IO;
using System.Windows;
using MinPlayer.App;
using MinPlayer.App.Library;
using MinPlayer.App.Music;

internal static class LayoutChecks
{
    public static async Task<int> RunAsync(string data, int width, int height, string fixtures)
    {
        var directory = Path.GetFullPath(data);
        var library = new LibraryRepository(directory);
        var media = Directory.EnumerateFiles(fixtures).Where(path => MediaFiles.KindOf(path) is not null)
            .Select(Path.GetFullPath).ToArray();
        if (media.Length == 0) throw new InvalidOperationException("Thư mục mẫu chưa có nhạc hoặc phim.");

        if (library.Recent().Count == 0)
        {
            // Dùng dữ liệu kiểm thử riêng để các ảnh đối chiếu có cùng nội dung ở mọi kích thước.
            var scanner = new LibraryScanner(library);
            await scanner.ScanAsync(media, [], null, CancellationToken.None);
            var items = media.Select(path => library.Find(path)).OfType<MediaItem>().Where(item => item.IsReady).ToArray();
            foreach (var item in items) library.MarkOpened(item.Id);
            foreach (var film in items.Where(item => item.Kind == MediaKind.Film).Take(3))
                library.SaveVideoProgress(film.Path, film.DurationMs / 3, film.DurationMs);
            var songs = items.Where(item => item.Kind == MediaKind.Music).Take(5).ToArray();
            if (songs.Length > 0)
            {
                library.AddRoot(Path.GetFullPath(fixtures));
                library.CreatePlaylist("Đêm Aurora", songs.Select(item => item.Id));
                foreach (var song in songs.Take(2))
                {
                    library.SetFavorite(song.Id, true);
                    library.NoteMusicPlayed(song.Id);
                }
                var queue = new MusicQueue([], null, new Random(25));
                queue.Reset(songs, 0);
                library.SaveMusic(new MusicPreferences(queue.Cursor, false, RepeatMode.Off), queue.Items);
            }
        }

        Environment.SetEnvironmentVariable("MINPLAYER_DATA_DIRECTORY", directory);
        return await ShowAsync(() => new MainWindow { Width = width, Height = height, Title = $"MinPlayer · {width}×{height}" });
    }

    public static Task<int> RunCinemaAsync(string media, int width, int height) => ShowAsync(() =>
    {
        var playback = new PlaybackSession();
        var window = new CinemaWindow(playback) { Width = width, Height = height, Title = $"MinPlayer · Trình chiếu {width}×{height}" };
        window.Closed += (_, _) => playback.Dispose();
        window.ContentRendered += (_, _) => { if (!playback.HasMedia) playback.Open(media); };
        return window;
    });

    private static Task<int> ShowAsync(Func<Window> createWindow)
    {
        var result = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        var thread = new Thread(() =>
        {
            try
            {
                var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
                app.Resources.MergedDictionaries.Add(new ResourceDictionary
                {
                    Source = new Uri("pack://application:,,,/MinPlayer;component/Aurora.xaml")
                });
                result.TrySetResult(app.Run(createWindow()));
            }
            catch (Exception error) { result.TrySetException(error); }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return result.Task;
    }
}
