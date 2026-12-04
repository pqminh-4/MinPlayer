using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Windows;
using System.Windows.Threading;
using LibVLCSharp.Shared;
using MinPlayer.App;
using MinPlayer.App.Library;

internal static class CinemaChecks
{
    public static Task<int> RunAsync(string directory, string fixtures)
    {
        var result = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        var sta = new Thread(() =>
        {
            var dispatcher = Dispatcher.CurrentDispatcher;
            _ = dispatcher.InvokeAsync(async () =>
            {
                try
                {
                    var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
                    app.Resources.MergedDictionaries.Add(new ResourceDictionary
                    {
                        Source = new Uri("pack://application:,,,/MinPlayer;component/Aurora.xaml")
                    });
                    await CheckAsync(directory, Path.GetFullPath(fixtures));
                    result.TrySetResult(0);
                }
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
        var work = Directory.CreateDirectory(Path.Combine(directory, Guid.NewGuid().ToString("N"))).FullName;
        var multi = Path.Combine(work, "Cực quang phương Bắc.mkv");
        File.Copy(Path.Combine(fixtures, "multi.mkv"), multi);
        var database = new LibraryRepository(work);
        var scanner = new LibraryScanner(database);
        await scanner.ScanAsync([multi], [], null, CancellationToken.None);
        var film = database.Find(multi) ?? throw new InvalidOperationException("Phim mẫu chưa được lập chỉ mục.");

        using (var playback = new PlaybackSession())
        {
            var window = new CinemaWindow(playback) { Width = 960, Height = 600 };
            window.Show();
            try
            {
                var formats = new (string Path, string Name)[]
                {
                    (Path.Combine(fixtures, "direct.mp4"), "MP4 H.264/AAC"), (multi, "MKV H.264/AAC nhiều track"),
                    (Path.Combine(fixtures, "hevc.mkv"), "MKV HEVC/AAC"), (Path.Combine(fixtures, "vp9.webm"), "WebM VP9/Opus")
                };
                foreach (var (path, name) in formats)
                {
                    playback.Open(path);
                    await Until(() => playback.IsPlaying && playback.CanSeek && Stats(playback.Player).DisplayedPictures > 8,
                        "phát và hiển thị " + name);
                    uint width = 0, height = 0;
                    Check(playback.Player.Size(0, ref width, ref height) && width >= 640 && height >= 360,
                        $"Giải mã và vẽ {name} ({width}×{height})");
                }
                playback.Open(multi);
                await Until(() => playback.CanControlVideo && playback.CanSeek && playback.Player.AudioTrackCount >= 2, "đọc track MKV");
                var player = playback.Player;
                var audio = player.AudioTrackDescription.First(track => track.Id >= 0 && track.Id != player.AudioTrack);
                Check(player.SetAudioTrack(audio.Id), "Chọn track âm thanh thứ hai");
                await Until(() => player.AudioTrack == audio.Id, "track âm thanh đã đổi");
                var subtitle = player.SpuDescription.First(track => track.Id >= 0);
                Check(player.SetSpu(subtitle.Id) && player.SetSpuDelay(200_000) && player.SpuDelay == 200_000,
                    "Bật phụ đề nhúng và đặt trễ +200 ms");
                foreach (var file in new[] { "Lời thoại ngoài.srt", "Phụ đề.ass" })
                {
                    var before = player.SpuDescription.Count(track => track.Id >= 0);
                    Check(window.AddSubtitle(Path.Combine(fixtures, file)), "Nạp " + file);
                    await Until(() => player.SpuDescription.Count(track => track.Id >= 0) > before, "phụ đề rời xuất hiện trong danh sách");
                }

                var chapters = player.FullChapterDescriptions(-1);
                Console.WriteLine($"Chapter | title {player.Title} | index {player.Chapter} | count {player.ChapterCount} | " +
                    string.Join(" / ", chapters.Select(chapter => $"{chapter.TimeOffset} {chapter.Name}")));
                Check(chapters.Length == 2 && chapters[1].Name?.Trim() == "Ánh cực quang", "Đọc hai chapter có tên Unicode");
                player.Chapter = 1;
                await Until(() => playback.ElapsedMs >= 8800 && player.Chapter == 1, "tua đến chapter hai");
                player.AspectRatio = "4:3";
                Check(player.AspectRatio == "4:3", "Đặt tỷ lệ 4:3");
                foreach (var rate in new[] { .5f, 1.25f, 2f, 1f })
                    Check(player.SetRate(rate) == 0 && Math.Abs(player.Rate - rate) < .01, $"Đặt tốc độ {rate:0.##}×");

                window.ToggleFloating();
                Check(window.IsFloating && window.Topmost && playback.Player == player && playback.IsPlaying, "Cửa sổ nổi giữ bộ phát native");
                window.ToggleFullscreen();
                Check(!window.IsFloating && window.IsFullscreen && window.Topmost && playback.IsPlaying, "Chuyển từ cửa sổ nổi sang toàn màn hình");
                window.ToggleFullscreen();
                Check(!window.IsFullscreen && !window.Topmost && playback.CanSeek, "Khôi phục cửa sổ có thể tua");

                playback.Seek(.37);
                await Until(() => Math.Abs(player.Time - 7400) < 1100, "tua chính xác đến khoảng 7,4 giây");
                playback.Pause();
                await Until(() => player.State == VLCState.Paused, "tạm dừng phim");
                database.SaveVideoProgress(multi, playback.ElapsedMs, playback.DurationMs);
                Check(database.ContinueWatching().Single().Item.Id == film.Id, "Thẻ Tiếp tục xem tham chiếu mục phim");
            }
            finally { window.Close(); }
        }

        var reopened = new LibraryRepository(work);
        var saved = reopened.ResumePosition(multi);
        Check(saved is > 6200 and < 9000, "Khôi phục vị trí từ phiên SQLite mới (ms): " + saved);
        using var session = new PlaybackSession();
        var cinema = new CinemaWindow(session) { Width = 960, Height = 600 };
        cinema.Show();
        try
        {
            session.Open(multi, resumeAt: saved);
            await Until(() => session.IsPlaying && Math.Abs(session.ElapsedMs - saved) < 600 && session.CanSeek, "tiếp tục đúng vị trí đã lưu");
            session.RestartVideo();
            await Until(() => session.ElapsedMs < 1400 && session.Player.Time < 1400, "phát lại từ đầu");
            var moved = Path.Combine(work, "Vị trí mới.mkv");
            File.Copy(multi, moved);
            await scanner.ScanAsync([moved], [], null, CancellationToken.None);
            var replacement = database.Find(moved)!;
            database.SaveVideoProgress(moved, 8500, 20000);
            database.Relink(film.Id, replacement);
            Check(database.Find(moved)?.Id == film.Id && database.ResumePosition(moved) == 8500,
                "Định vị lại giữ vị trí gần nhất khi đường dẫn đích đã có trong thư viện");
            database.SaveVideoProgress(moved, 20000, 20000);
            Check(database.ContinueWatching().Count == 0, "Phim đã xem xong rời khỏi Tiếp tục xem");

            var stopwatch = Stopwatch.StartNew();
            session.Open(Path.Combine(fixtures, "4k.mp4"));
            await Until(() => Stats(session.Player).DisplayedPictures > 0, "khung hình 4K đầu tiên");
            var startup = stopwatch.ElapsedMilliseconds;
            uint x = 0, y = 0;
            Check(session.Player.Size(0, ref x, ref y) && (x, y) == (3840u, 2160u), "Native video nhận luồng 3840×2160");
            await Until(() => session.ElapsedMs >= 9500, "phát gần hết mẫu 4K");
            var stats = Stats(session.Player);
            Check(stats.DisplayedPictures > 250, "4K 30 fps qua VideoView");
            Console.WriteLine($"4K | {startup} ms tới khung đầu | {stats.DecodedVideo} giải mã | {stats.DisplayedPictures} hiển thị | {stats.LostPictures} mất | mốc {session.ElapsedMs} ms");

            await CheckStreamsAsync(session, fixtures);
        }
        finally
        {
            await session.StopAsync();
            cinema.Close();
        }
    }

    private static async Task CheckStreamsAsync(PlaybackSession player, string fixtures)
    {
        using var server = new MediaServer(fixtures);
        Check(PlaybackSession.ReadStreamAddress("file:///C:/film.mp4") is null &&
              PlaybackSession.ReadStreamAddress("https://user:secret@example.test/video") is null &&
              PlaybackSession.ReadStreamAddress("https://example.test/a.mp4?t=1") is not null, "Chỉ nhận URL HTTP(S) hợp lệ");
        player.OpenStream(server.Address("direct.mp4?token=fixture"));
        await Until(() => player.IsPlaying && player.CanSeek && Stats(player.Player).DisplayedPictures > 8, "HTTP MP4 trực tiếp");
        Check(player.CurrentPath is null && player.Title == "direct", "URL phát được và không đưa query vào tiêu đề hay đường dẫn thư viện");
        player.Seek(.5);
        await Until(() => player.ElapsedMs >= 9500, "tua HTTP với Range");

        player.OpenStream(server.Address("missing.mp4"));
        await Until(() => player.CanRetryStream && !player.HasStarted, "HTTP 404");
        Check(!player.CanSeek, "HTTP 404 hiển thị Thử lại, tắt thanh tua");
        player.OpenStream(server.Address("slow.mp4"));
        await Until(() => player.CanCancelStream, "trạng thái đang kết nối");
        await player.CancelStreamAsync();
        Check(player.CanRetryStream && player.Status.Contains("hủy", StringComparison.Ordinal), "Hủy kết nối vẫn giữ URL để thử lại");

        player.OpenStream(server.Address("stream.m3u8"));
        await Until(() => player.IsPlaying && Stats(player.Player).DisplayedPictures > 8, "HLS VOD không DRM");
        Check(player.HasStarted, "Hiển thị video qua HLS VOD không DRM");

        player.OpenStream(server.Address("live.m3u8"));
        await Until(() => player.Title == "live" && player.IsPlaying && player.HasStarted &&
            Stats(player.Player).DisplayedPictures > 8, "HLS live hiển thị khung hình");
        server.Offline = true;
        await Until(() => player.CanRetryStream, "HLS mất kết nối giữa phiên", 27);
        Check(player.Status.Contains("Mất kết nối", StringComparison.Ordinal) && !player.CanSeek, "HLS báo mất kết nối và khóa tua");
        server.Offline = false;
        player.RetryStream();
        await Until(() => !player.CanRetryStream && player.HasStarted && player.IsPlaying &&
            Stats(player.Player).DisplayedPictures > 8, "HLS phát lại khi kết nối trở về");
        Check(true, "Thử lại phát HLS sau khi máy chủ phục hồi");
    }

    private static MediaStats Stats(MediaPlayer player)
    {
        using var media = player.Media;
        return media?.Statistics ?? default;
    }

    private static async Task Until(Func<bool> predicate, string description, int seconds = 10)
    {
        var elapsed = Stopwatch.StartNew();
        while (!predicate())
        {
            if (elapsed.Elapsed > TimeSpan.FromSeconds(seconds))
                throw new TimeoutException("Hết thời gian kiểm tra " + description);
            await Task.Delay(70);
        }
    }

    private static void Check(bool pass, string description)
    {
        if (!pass) throw new InvalidOperationException(description);
        Console.WriteLine("ĐẠT  " + description);
    }

    private sealed class MediaServer : IDisposable
    {
        private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
        private readonly string _fixtures;
        private readonly CancellationTokenSource _stop = new();
        public volatile bool Offline;

        public MediaServer(string fixtures)
        {
            _fixtures = fixtures;
            _listener.Start();
            _ = AcceptAsync();
        }

        public Uri Address(string name) => new($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}/{name}");

        private async Task AcceptAsync()
        {
            try
            {
                while (!_stop.IsCancellationRequested)
                    _ = RespondAsync(await _listener.AcceptTcpClientAsync(_stop.Token), _stop.Token);
            }
            catch (OperationCanceledException) { }
            catch (SocketException) when (_stop.IsCancellationRequested) { }
        }

        private async Task RespondAsync(TcpClient client, CancellationToken stop)
        {
            // Chỉ phục vụ fixture trên loopback và ngắt socket để tái hiện rớt mạng.
            using (client)
            {
                try
                {
                    await using var response = client.GetStream();
                    using var reader = new StreamReader(response, Encoding.ASCII, leaveOpen: true);
                    var request = await reader.ReadLineAsync(stop);
                    if (request is null || Offline) return;
                    var parts = request.Split(' ');
                    if (parts.Length < 3) return;
                    var name = Path.GetFileName(parts[1].Split('?')[0]);
                    var start = 0;
                    var range = false;
                    while (await reader.ReadLineAsync(stop) is { Length: > 0 } header)
                    {
                        if (header.StartsWith("Range: bytes=", StringComparison.OrdinalIgnoreCase) &&
                            int.TryParse(header[13..].Split('-')[0], out var offset))
                        {
                            range = true;
                            start = offset;
                        }
                    }
                    if (name == "slow.mp4")
                    {
                        await Task.Delay(TimeSpan.FromSeconds(30), stop);
                        return;
                    }
                    var path = Path.Combine(_fixtures, name);
                    byte[] bytes;
                    if (name == "live.m3u8")
                        bytes = Encoding.UTF8.GetBytes("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:2,\nstream0.ts\n#EXTINF:2,\nstream1.ts\n#EXTINF:2,\nstream2.ts\n");
                    else if (!File.Exists(path))
                    {
                        await response.WriteAsync("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"u8.ToArray(), stop);
                        return;
                    }
                    else bytes = await File.ReadAllBytesAsync(path, stop);
                    start = Math.Clamp(start, 0, bytes.Length - 1);
                    var mime = Path.GetExtension(name) switch { ".m3u8" => "application/vnd.apple.mpegurl", ".ts" => "video/mp2t", _ => "video/mp4" };
                    var partial = range ? $"Content-Range: bytes {start}-{bytes.Length - 1}/{bytes.Length}\r\n" : "";
                    var head = range ? "206 Partial Content" : "200 OK";
                    await response.WriteAsync(Encoding.ASCII.GetBytes($"HTTP/1.1 {head}\r\nContent-Type: {mime}\r\n" +
                        $"Accept-Ranges: bytes\r\nContent-Length: {bytes.Length - start}\r\n{partial}Connection: close\r\n\r\n"), stop);
                    if (parts[0] != "HEAD") await response.WriteAsync(bytes.AsMemory(start), stop);
                }
                catch (IOException) { }
                catch (OperationCanceledException) { }
            }
        }

        public void Dispose()
        {
            _stop.Cancel();
            _listener.Stop();
            _stop.Dispose();
        }
    }
}
