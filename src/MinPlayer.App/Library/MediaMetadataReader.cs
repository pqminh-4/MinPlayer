using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using LibVLCSharp.Shared;

namespace MinPlayer.App.Library;

internal sealed class MediaMetadataReader(string artworkDirectory) : IDisposable
{
    private LibVLC? _engine;

    public async Task<MediaItem> ReadAsync(FileInfo file, MediaKind kind, CancellationToken token)
    {
        var item = new MediaItem(0, file.FullName, kind, Path.GetFileNameWithoutExtension(file.Name), "", "", 0,
            file.Length, file.LastWriteTimeUtc.Ticks, 0, 0, null, MediaAvailability.Unreadable);

        _engine ??= new LibVLC("--no-audio", "--no-spu", "--no-video-title-show", "--avcodec-hw=none");
        using var media = new Media(_engine, file.FullName, FromType.FromPath);
        var status = await ParseOnWorkerAsync(media, token).ConfigureAwait(false);
        token.ThrowIfCancellationRequested();
        if (status != MediaParsedStatus.Done)
            return item;

        var tracks = media.Tracks ?? [];
        var track = tracks.FirstOrDefault(x => x.TrackType == TrackType.Video);
        if (kind == MediaKind.Film ? track.TrackType != TrackType.Video : !tracks.Any(x => x.TrackType == TrackType.Audio))
            return item;

        var width = track.TrackType == TrackType.Video ? (int)track.Data.Video.Width : 0;
        var height = track.TrackType == TrackType.Video ? (int)track.Data.Video.Height : 0;
        return item with
        {
            Title = ValueOr(media.Meta(MetadataType.Title), item.Title),
            Artist = ValueOr(media.Meta(MetadataType.Artist), ""),
            Album = ValueOr(media.Meta(MetadataType.Album), ""),
            DurationMs = Math.Max(0, media.Duration),
            Width = width,
            Height = height,
            Artwork = await ReadArtworkAsync(item, media, width, height, token).ConfigureAwait(false),
            Availability = MediaAvailability.Ready
        };
    }

    private async Task<string?> ReadArtworkAsync(MediaItem item, Media media, int width, int height, CancellationToken token)
    {
        var key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes($"{item.Path}\n{item.ModifiedTicks}\n{item.Size}")));
        var path = Path.Combine(artworkDirectory, key + ".jpg");
        if (File.Exists(path))
            return path;

        try
        {
            var image = item.Kind == MediaKind.Film ? await VideoFrameAsync(media, width, height, token).ConfigureAwait(false)
                : EmbeddedCover(item.Path);
            if (image is null)
                return null;

            token.ThrowIfCancellationRequested();
            // Ghi vào tệp tạm cùng thư mục để giao diện chỉ đọc ảnh đã mã hóa hoàn chỉnh.
            var temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                using (var output = File.Create(temporary))
                {
                    var encoder = new JpegBitmapEncoder { QualityLevel = 83 };
                    encoder.Frames.Add(BitmapFrame.Create(image));
                    encoder.Save(output);
                }
                File.Move(temporary, path, overwrite: true);
                return path;
            }
            finally
            {
                File.Delete(temporary);
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or NotSupportedException or ArgumentException
            or TagLib.CorruptFileException or TagLib.UnsupportedFormatException)
        {
            return null;
        }
    }

    private static BitmapSource? EmbeddedCover(string path)
    {
        using var tag = TagLib.File.Create(path, TagLib.ReadStyle.None);
        var picture = tag.Tag.Pictures.FirstOrDefault(p => p.Type == TagLib.PictureType.FrontCover) ?? tag.Tag.Pictures.FirstOrDefault();
        if (picture is null || picture.Data.Count is <= 0 or > 12_000_000)
            return null;

        using var bytes = new MemoryStream(picture.Data.Data, writable: false);
        var image = new BitmapImage();
        image.BeginInit();
        image.StreamSource = bytes;
        image.CacheOption = BitmapCacheOption.OnLoad;
        image.DecodePixelWidth = 384;
        image.EndInit();
        image.Freeze();
        return image;
    }

    private async Task<BitmapSource?> VideoFrameAsync(Media media, int sourceWidth, int sourceHeight, CancellationToken token)
    {
        if (_engine is null || sourceWidth <= 0 || sourceHeight <= 0)
            return null;

        var scale = Math.Min(384d / sourceWidth, 216d / sourceHeight);
        var width = Math.Max(1, (int)(sourceWidth * scale));
        var height = Math.Max(1, (int)(sourceHeight * scale));
        var stride = (width * 4 + 31) & ~31;
        var length = stride * height;
        var alignedLines = (height + 31) & ~31;
        var raw = Marshal.AllocHGlobal(stride * alignedLines + 31);
        var aligned = (nint)(((long)raw + 31) & ~31L);
        var firstFrame = new TaskCompletionSource<byte[]?>(TaskCreationOptions.RunContinuationsAsynchronously);

        try
        {
            // Bộ giải mã ảnh xem trước dùng vùng nhớ riêng và không mở cửa sổ hay phát âm thanh.
            using var frameReader = new LibVLCSharp.Shared.MediaPlayer(_engine);
            frameReader.EncounteredError += (_, _) => firstFrame.TrySetResult(null);
            frameReader.SetVideoFormat("RV32", (uint)width, (uint)height, (uint)stride);
            frameReader.SetVideoCallbacks((_, planes) =>
            {
                Marshal.WriteIntPtr(planes, aligned);
                return aligned;
            }, (_, _, _) =>
            {
                if (!firstFrame.Task.IsCompleted)
                {
                    var pixels = new byte[length];
                    Marshal.Copy(aligned, pixels, 0, pixels.Length);
                    firstFrame.TrySetResult(pixels);
                }
            }, null);

            if (!frameReader.Play(media))
                return null;

            byte[]? frame;
            try
            {
                frame = await firstFrame.Task.WaitAsync(TimeSpan.FromSeconds(3), token).ConfigureAwait(false);
            }
            catch (TimeoutException)
            {
                return null;
            }
            finally
            {
                frameReader.Stop();
            }

            if (frame is null)
                return null;
            var image = BitmapSource.Create(width, height, 96, 96, PixelFormats.Bgr32, null, frame, stride);
            image.Freeze();
            return image;
        }
        finally
        {
            Marshal.FreeHGlobal(raw);
        }
    }

    private static string ValueOr(string? value, string fallback) => string.IsNullOrWhiteSpace(value) ? fallback : value.Trim();

    private static async Task<MediaParsedStatus> ParseOnWorkerAsync(Media media, CancellationToken token)
    {
        try
        {
            return await media.Parse(MediaParseOptions.ParseLocal, 3000, token).ConfigureAwait(false);
        }
        finally
        {
            // LibVLCSharp có thể tiếp tục trên luồng callback của LibVLC. Ra khỏi callback trước khi đọc hoặc hủy đối tượng native.
            await Task.Yield();
        }
    }

    public void Dispose() => _engine?.Dispose();
}
