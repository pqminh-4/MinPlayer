using System.Diagnostics;
using System.IO;
using LibVLCSharp.Shared;
using MinPlayer.App.Library;

if (args is ["--music", var musicWork, var musicFixtures])
    return await MusicChecks.RunAsync(musicWork, musicFixtures);
if (args is ["--transport", var transportTitle])
    return await MusicChecks.CheckTransportAsync(transportTitle);
if (args is ["--cinema", var cinemaWork, var cinemaFixtures])
    return await CinemaChecks.RunAsync(cinemaWork, cinemaFixtures);
if (args is ["--layout", var layoutData, var width, var height, var layoutFixtures])
    return await LayoutChecks.RunAsync(layoutData, int.Parse(width), int.Parse(height), layoutFixtures);
if (args is ["--layout-cinema", var filmPath, var filmWidth, var filmHeight])
    return await LayoutChecks.RunCinemaAsync(Path.GetFullPath(filmPath), int.Parse(filmWidth), int.Parse(filmHeight));

if (args.Length != 3)
    throw new ArgumentException("Truyền thư mục kiểm thử, một MP3 có ảnh bìa và một MP4 có hình.");

var work = Path.Combine(Path.GetFullPath(args[0]), Guid.NewGuid().ToString("N"));
var media = Directory.CreateDirectory(Path.Combine(work, "Thư viện đêm")).FullName;
var moved = Path.Combine(work, "Đĩa mới");
var mp3 = Path.Combine(media, "Đêm cực quang.mp3");
var mp4 = Path.Combine(media, "Khung cảnh Bắc Cực.mp4");
File.Copy(args[1], mp3);
File.Copy(args[2], mp4);
var broken = Path.Combine(media, "Tệp lỗi.mp3");
File.WriteAllText(broken, "Đây là tệp kiểm thử dữ liệu hỏng.");

Core.Initialize();
var library = new LibraryRepository(Path.Combine(work, "data"));
var scanner = new LibraryScanner(library);
Console.WriteLine("Đang quét bộ tệp kiểm thử…");
ScanStatus first;
try
{
    first = await scanner.ScanAsync([], [media], new StatusPrinter(), CancellationToken.None);
}
catch (Exception failure)
{
    Console.WriteLine(failure);
    return 1;
}
Check(first.Visited == 3 && first.Issues == 1, "Quét bỏ qua dữ liệu hỏng và đọc cả hai tệp hợp lệ");
var music = library.Find(mp3)!;
var film = library.Find(mp4)!;
Check(music.IsReady && music.DurationMs > 0 && File.Exists(music.Artwork), "Đọc thời lượng và lưu ảnh bìa MP3");
Check(film.IsReady && film.Width > 0 && film.Height > 0 && File.Exists(film.Artwork), "Lưu thumbnail từ khung MP4 thật");
Check(library.Find(broken)?.Availability == MediaAvailability.Unreadable, "Tệp hỏng có trạng thái trong danh mục");
var repeat = await scanner.ScanAsync([], [media, media + Path.DirectorySeparatorChar], null, CancellationToken.None);
Check(repeat.Visited == 3 && library.ItemsUnder(media).Count == 3 && library.Find(mp3)?.Id == music.Id, "Quét lại không trùng tệp và giữ ID");

var byTitle = library.Search(new LibraryQuery(MediaKind.Music, "ĐÊM CỰC QUANG", "All", LibrarySort.Title));
var unaccented = library.Search(new LibraryQuery(MediaKind.Music, "dem cuc quang", "All", LibrarySort.Title));
Check(byTitle.Items.Single().Id == music.Id && unaccented.Items.Single().Id == music.Id, "Tìm tên tiếng Việt có dấu và không dấu");
Check(library.Search(new LibraryQuery(MediaKind.Film, "", "MKV", LibrarySort.Title)).Total == 0 &&
      library.Search(new LibraryQuery(MediaKind.Film, "", "MP4", LibrarySort.Title)).Total == 1, "Bộ lọc định dạng phim");
library.MarkOpened(music.Id);

var beforeMove = Path.Combine(work, Path.GetFileName(mp3));
File.Move(mp3, beforeMove);
using (var cancellation = new CancellationTokenSource())
{
    var canceled = false;
    try { await scanner.ScanAsync([], [media], new CancelAfterFirst(cancellation), cancellation.Token); }
    catch (OperationCanceledException) { canceled = true; }
    Check(canceled, "Hủy được lượt quét đang chạy");
}
Check(library.Find(mp3)?.IsReady == true, "Hủy quét không đánh dấu thiếu ngoài ý muốn");
File.Move(beforeMove, mp3);
Directory.Move(media, moved);
await scanner.ScanAsync([], [media], null, CancellationToken.None);
Check(library.Roots().Single().IsMissing && library.Find(mp3)?.Availability == MediaAvailability.Missing,
    "Mất thư mục được nhận diện và mục vẫn còn trong danh mục");

var newPath = Path.Combine(moved, Path.GetFileName(mp3));
await scanner.ScanAsync([newPath], [], null, CancellationToken.None);
var relocated = await scanner.RelinkAsync(music, newPath, CancellationToken.None);
Check(relocated?.Id == music.Id && relocated.IsReady && library.Find(mp3) is null && library.Recent().Single().Id == music.Id,
    "Định vị lại đường dẫn đã được quét và giữ ID cùng lịch sử");

var benchmark = new LibraryRepository(Path.Combine(work, "benchmark"));
var example = music with { Album = "Vũ trụ tĩnh lặng", Artist = "Hà Nội Đêm", Artwork = null };
benchmark.WriteBatch(Enumerable.Range(1, 10_000).Select(index => example with
{
    Title = $"Đêm Cực Quang {index}", Path = Path.Combine(work, $"aurora-{index}.mp3")
}));
var queries = new[] { "dem", "Ha Noi Dem", "vu tru tinh lang", "đêm cực quang 999" };
foreach (var query in queries)
    Check(benchmark.Search(new LibraryQuery(MediaKind.Music, query, "All", LibrarySort.Title)).Total > 0, $"Chỉ mục khớp {query}");

var measurements = new List<double>();
for (var i = 0; i < 80; i++)
{
    var start = Stopwatch.GetTimestamp();
    _ = benchmark.Search(new LibraryQuery(MediaKind.Music, queries[i % queries.Length], "All", LibrarySort.Title));
    measurements.Add(Stopwatch.GetElapsedTime(start).TotalMilliseconds);
}
measurements.Sort();
var p95 = measurements[(int)Math.Ceiling(measurements.Count * 0.95) - 1];
Check(p95 < 200, $"Tìm kiếm 10.000 mục, P95 {p95:0.0} ms qua 80 truy vấn");
Console.WriteLine($"Dữ liệu xác minh nằm tại {work}");
return 0;

static void Check(bool condition, string label)
{
    if (!condition) throw new InvalidOperationException(label);
    Console.WriteLine($"Đạt — {label}");
}

file sealed class StatusPrinter : IProgress<ScanStatus>
{
    public void Report(ScanStatus status) => Console.WriteLine($"{status.Visited}/{status.Total} {Path.GetFileName(status.CurrentPath)}");
}

file sealed class CancelAfterFirst(CancellationTokenSource cancellation) : IProgress<ScanStatus>
{
    public void Report(ScanStatus status)
    {
        if (status.Visited > 0)
            cancellation.Cancel();
    }
}
