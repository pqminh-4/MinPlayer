using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using System.Windows.Threading;
using MinPlayer.App;
using MinPlayer.App.Library;
using MinPlayer.App.Music;
using Windows.Media.Control;

internal static class MusicChecks
{
    public static Task<int> RunAsync(string directory, string fixtures)
    {
        var result = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        var sta = new Thread(() =>
        {
            var dispatcher = Dispatcher.CurrentDispatcher;
            _ = dispatcher.InvokeAsync(async () =>
            {
                try { await CheckAsync(directory, fixtures); result.TrySetResult(0); }
                catch (Exception error) { Console.WriteLine(error); result.TrySetResult(1); }
                finally { dispatcher.BeginInvokeShutdown(DispatcherPriority.Background); }
            });
            Dispatcher.Run();
        });
        sta.SetApartmentState(ApartmentState.STA);
        sta.Start();
        return result.Task;
    }

    private static async Task CheckAsync(string directory, string fixtures)
    {
        var work = Path.Combine(Path.GetFullPath(directory), Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(work);
        var formats = new[] { "mp3", "flac", "wav", "m4a", "ogg" };
        var paths = formats.Select(format => Directory.EnumerateFiles(fixtures, "*." + format).Single()).ToArray();
        using var playback = new PlaybackSession();
        var database = new LibraryRepository(work);
        var scanner = new LibraryScanner(database);
        var scan = await Task.Run(() => scanner.ScanAsync(paths, [], null, CancellationToken.None));
        Check(scan.Visited == 5 && scan.Issues == 0, "Nhập MP3, FLAC, WAV, M4A và Ogg");
        var tracks = paths.Select(path => database.Find(path)!).ToArray();
        Check(tracks.All(track => track.IsReady), "Cả năm định dạng được đọc và sẵn sàng phát");

        var playlist = database.CreatePlaylist("Đêm Việt", [tracks[0].Id, tracks[1].Id, tracks[0].Id]);
        database.RenamePlaylist(playlist, "Đêm Aurora");
        var savedTracks = database.TracksInPlaylist(playlist);
        Check(savedTracks.Select(entry => entry.Track.Id).SequenceEqual(new[] { tracks[0].Id, tracks[1].Id, tracks[0].Id }), "Playlist giữ thứ tự và bài lặp");
        database.SetFavorite(tracks[0].Id, true);

        var m3u = Path.Combine(work, "Đêm Aurora.m3u8");
        PlaylistFiles.Export(m3u, savedTracks.Select(entry => entry.Track));
        File.AppendAllText(m3u, "https://example.test/media.mp3\n");
        var imported = PlaylistFiles.Import(m3u);
        Check(imported.Skipped == 1 && imported.Paths.SequenceEqual(savedTracks.Select(entry => entry.Track.Path)), "M3U8 UTF-8 giữ thứ tự, Unicode và bỏ qua URL");
        var lrc = Path.Combine(work, "Lời Việt.lrc");
        File.WriteAllText(lrc, "[offset:+200]\n[00:01.25][00:04]Ánh sao\n[00:02.501]Hà Nội đêm\n");
        var lines = Lyrics.Load(lrc);
        Check(lines.Count == 3 && lines[0].TimeMs == 1450 && Lyrics.At(lines, 3000)?.Text == "Hà Nội đêm", "LRC đồng bộ, nhiều mốc trên một dòng và offset");

        foreach (var track in tracks)
        {
            playback.Open(track.Path);
            await Until(() => playback.IsPlaying && playback.CanSeek);
            Check(playback.HasStarted, $"Giải mã và phát {track.Format} bằng LibVLC");
        }

        var queue = new MusicQueue([], null, new Random(25));
        var first = queue.Reset(tracks, 0)!;
        var seen = new HashSet<string> { first.Slot };
        for (var i = 1; i < tracks.Length; i++)
        {
            var next = queue.Advance(1, true, true, RepeatMode.Off, new HashSet<string>());
            Check(next is not null && seen.Add(next.Slot), $"Trộn bài không lặp trước khi hết lượt ({i})");
            queue.Select(next);
        }
        Check(queue.Advance(1, true, true, RepeatMode.One, new HashSet<string>()) == queue.Current, "Lặp một bài giữ đúng mục hiện tại");
        Check(queue.Advance(1, true, true, RepeatMode.All, new HashSet<string>())?.Slot != queue.Cursor, "Lặp toàn bộ bắt đầu lượt trộn mới");
        queue.Move(first.Slot, 2);
        database.SaveMusic(new MusicPreferences(queue.Cursor, true, RepeatMode.All, Output: "minplayer-test-unplugged"), queue.Items);
        var restored = new LibraryRepository(work).RestoreMusic();
        Check(restored.Queue[2].Slot == first.Slot && restored.Preferences.Cursor == queue.Cursor, "Khôi phục vị trí và thứ tự hàng đợi sau khi mở lại cơ sở dữ liệu");
        Check(new LibraryRepository(work).Playlists().Single().Name == "Đêm Aurora" && database.Favorites().Count == 1, "Khôi phục playlist và yêu thích");

        var clock = new StepClock();
        using var music = new MusicViewModel(database, playback, track => playback.Open(track.Path, track.Title, track.Artist), clock);
        Check(music.Output.Length == 0 && database.RestoreMusic().Preferences.Output is null, "Thiết bị đã mất chuyển về mặc định và cập nhật tùy chọn");
        if (music.Devices.Count > 1)
        {
            var selected = music.Devices.Skip(1).FirstOrDefault(device => !string.Equals(device.Id, playback.Player.OutputDevice, StringComparison.OrdinalIgnoreCase))
                ?? music.Devices[1];
            music.Output = selected.Id;
            await Until(() => string.Equals(playback.Player.OutputDevice, selected.Id, StringComparison.OrdinalIgnoreCase));
            Check(music.Output == selected.Id, "LibVLC chuyển phiên phát sang thiết bị Windows được chọn");
            music.Output = "";
        }
        Console.WriteLine($"Số thiết bị đầu ra thực phát hiện được: {music.Devices.Count - 1}");
        music.PlayTracks([tracks[0], tracks[1]]);
        await Until(() => playback.IsPlaying && playback.CanSeek);
        music.ApplyPreset("Bass");
        await Until(() => database.RestoreMusic().Preferences.Gain is [6, ..]);
        Check(playback.ApplyEqualizer(true, music.Bands.Select(band => band.Gain).ToList(), music.Preamp), "LibVLC áp dụng EQ 10 băng");
        playback.Seek(.98);
        await Until(() => playback.IsPlaying && string.Equals(playback.CurrentPath, tracks[1].Path, StringComparison.OrdinalIgnoreCase));
        Check(database.RecentMusic().Count >= 2, "Hàng đợi tự phát tiếp và lưu lịch sử thực");
        music.SetSleep(15);
        clock.Now = clock.Now.AddMinutes(16);
        await Until(() => !music.HasSleepTimer && !playback.IsPlaying);
        Check(music.Message.Contains("hẹn giờ", StringComparison.Ordinal), "Hẹn giờ hết hạn tạm dừng phiên phát");

        var replacement = tracks[4];
        database.AddToPlaylist(playlist, replacement.Id);
        database.SetFavorite(replacement.Id, true);
        database.Relink(tracks[0].Id, replacement);
        Check(database.TracksInPlaylist(playlist).Count(entry => entry.Track.Id == tracks[0].Id) == 3 &&
              database.Favorites().Single().Id == tracks[0].Id, "Định vị lại giữ tham chiếu playlist và hợp nhất yêu thích");
    }

    public static async Task<int> CheckTransportAsync(string title)
    {
        try
        {
            var manager = await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
            GlobalSystemMediaTransportControlsSession? match = null;
            foreach (var candidate in manager.GetSessions())
            {
                if ((await candidate.TryGetMediaPropertiesAsync()).Title == title) { match = candidate; break; }
            }
            Check(match is not null, "Windows nhận phiên SMTC của MinPlayer");
            Check(await match!.TryPauseAsync(), "Gửi Pause qua điều khiển media Windows");
            await Until(() => match.GetPlaybackInfo().PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Paused);
            Check(await match.TryPlayAsync(), "Gửi Play qua điều khiển media Windows");
            await Until(() => match.GetPlaybackInfo().PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing);
            return 0;
        }
        catch (Exception error) { Console.WriteLine(error); return 1; }
    }

    private static async Task Until(Func<bool> condition)
    {
        var start = Stopwatch.GetTimestamp();
        while (!condition())
        {
            if (Stopwatch.GetElapsedTime(start) > TimeSpan.FromSeconds(8)) throw new TimeoutException("Chờ trạng thái phát quá 8 giây.");
            await Task.Delay(55);
        }
    }

    private static void Check(bool condition, string label)
    {
        if (!condition) throw new InvalidOperationException(label);
        Console.WriteLine($"Đạt — {label}");
    }

    private sealed class StepClock : TimeProvider
    {
        public DateTimeOffset Now { get; set; } = DateTimeOffset.UtcNow;
        public override DateTimeOffset GetUtcNow() => Now;
    }
}
