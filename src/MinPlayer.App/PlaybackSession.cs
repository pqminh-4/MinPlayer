using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.CompilerServices;
using System.Windows.Threading;
using LibVLCSharp.Shared;
using MinPlayer.App.Library;

namespace MinPlayer.App;

internal sealed class PlaybackSession : INotifyPropertyChanged, IDisposable
{
    private readonly LibVLC _engine;
    private readonly DispatcherTimer _refreshTimer;
    private string? _path;
    private string? _displayTitle;
    private string? _artist;
    private VLCState _state = VLCState.NothingSpecial;
    private long _elapsed;
    private long _duration;
    private int _volume = 65;
    private bool _canSeek;
    private bool _openFailed;
    private bool _disposed;
    private string? _output;
    private bool _pauseWhenReady;
    private Uri? _stream;
    private bool _streamStopped;
    private bool _streamVideo;
    private bool _streamBuffering;
    private bool _streamCancelled;
    private long _lastStreamMovement;
    private long _resumeAt;
    private int _request;
    private bool _switching;
    private Task _nativeStop = Task.CompletedTask;

    public PlaybackSession()
    {
        Core.Initialize();
        // Đưa phụ đề tương đối lên trên thanh điều khiển video ở cạnh dưới.
        _engine = new LibVLC("--no-video-title-show", "--no-media-library", "--subsdec-encoding=UTF-8", "--sub-margin=136");
        Player = new MediaPlayer(_engine);
        _refreshTimer = new DispatcherTimer(DispatcherPriority.Background)
        {
            Interval = TimeSpan.FromMilliseconds(125)
        };
        _refreshTimer.Tick += OnRefresh;
        _refreshTimer.Start();
    }

    public event PropertyChangedEventHandler? PropertyChanged;
    public event EventHandler? TrackChanged;
    public event EventHandler? PositionLeaving;
    public event EventHandler? PlaybackStarted;
    public event EventHandler? PlaybackEnded;
    public event EventHandler? PlaybackFailed;

    public MediaPlayer Player { get; }
    public string? CurrentPath => _path;
    public long ElapsedMs => _elapsed;
    public long DurationMs => _duration;
    public bool HasStarted { get; private set; }
    public bool HasMedia => _path is not null || _stream is not null;
    public bool IsStream => _stream is not null;
    public bool IsVideo => _stream is not null ? _streamVideo : _path is not null && MediaFiles.KindOf(_path) == MediaKind.Film;
    public bool IsPlaying => _state == VLCState.Playing;
    public bool CanSeek => _canSeek;
    public bool CanRestartVideo => IsVideo && (_canSeek || _state == VLCState.Ended);
    public bool CanControlVideo => IsVideo && HasStarted && !_switching && !_openFailed &&
        _state is VLCState.Playing or VLCState.Paused;
    public bool CanCancelStream => _stream is not null && !_streamCancelled && !_openFailed &&
        (_streamBuffering || _state is VLCState.Opening or VLCState.Buffering);
    public bool CanRetryStream => _stream is not null && (_openFailed || _streamCancelled);
    public bool HasStreamNotice => CanCancelStream || CanRetryStream;
    public bool NeedsAsyncStop => !_nativeStop.IsCompleted || _stream is not null && !_streamStopped;
    internal int SourceRevision => _request;
    public string Title => _displayTitle ?? Path.GetFileNameWithoutExtension(_path) ?? "Chưa phát nội dung";
    public string MediaType => _stream is not null ? _stream.IdnHost : _path is null ? "Thư viện cá nhân" : IsVideo ? "Phim" : string.IsNullOrEmpty(_artist) ? "Nhạc" : _artist;
    public string ElapsedText => FormatTime(_elapsed);
    public string DurationText => _stream is not null && _duration <= 0 ? "—" : FormatTime(_duration);
    public double Progress => _duration > 0 ? Math.Clamp((double)_elapsed / _duration, 0, 1) : 0;
    public string PlayLabel => IsPlaying ? "Tạm dừng" : "Phát";
    public string PlayGlyph => IsPlaying ? "\uE769" : "\uE768";

    public string Status => _stream is not null ? StreamStatus :
        _openFailed ? "Không thể mở tệp. Hãy kiểm tra rồi thử lại." : StateStatus;
    private string StreamStatus => (_streamCancelled, _openFailed, CanCancelStream, HasStarted) switch
    {
        (true, _, _, _) => "Đã hủy mở URL.",
        (_, true, _, true) => "Mất kết nối với nguồn phát.",
        (_, true, _, _) => "Không thể phát URL này.",
        (_, _, true, true) => "Đang tải thêm dữ liệu…",
        (_, _, true, _) => "Đang kết nối…",
        _ => StateStatus
    };
    private string StateStatus => _state switch
    {
        VLCState.Opening or VLCState.Buffering => "Đang tải…",
        VLCState.Playing => "Đang phát",
        VLCState.Paused => "Đã tạm dừng",
        VLCState.Ended => "Đã phát xong",
        VLCState.Error => "Không thể phát tệp này.",
        _ => HasMedia ? "Sẵn sàng" : "Mở tệp nhạc, phim hoặc URL để bắt đầu."
    };

    public double Volume
    {
        get => _volume;
        set
        {
            var volume = (int)Math.Clamp(Math.Round(value), 0, 100);
            if (volume == _volume)
                return;

            _volume = volume;
            if (!_switching && _nativeStop.IsCompleted) Player.Volume = volume;
            Notify();
        }
    }

    public void Open(string path, string? title = null, string? artist = null, long resumeAt = 0) =>
        RequestOpen(path, null, title, artist, resumeAt);

    public static Uri? ReadStreamAddress(string address) =>
        Uri.TryCreate(address.Trim(), UriKind.Absolute, out var uri) && uri.Scheme is "http" or "https" &&
        uri.Host.Length > 0 && uri.UserInfo.Length == 0 ? uri : null;

    public static bool IsVideoAddress(Uri uri) => MediaFiles.KindOf(uri.AbsolutePath) != MediaKind.Music;

    public void OpenStream(Uri uri)
    {
        if (ReadStreamAddress(uri.OriginalString) is null)
            throw new ArgumentException("Cần URL HTTP hoặc HTTPS hợp lệ.", nameof(uri));
        var file = Path.GetFileNameWithoutExtension(Uri.UnescapeDataString(uri.AbsolutePath));
        RequestOpen(null, uri, string.IsNullOrWhiteSpace(file) ? uri.IdnHost : file, null, 0);
    }

    public void RetryStream()
    {
        if (_stream is { } uri && CanRetryStream)
            RequestOpen(null, uri, _displayTitle, null, _elapsed);
    }

    public async Task CancelStreamAsync()
    {
        if (!CanCancelStream) return;
        ++_request;
        _streamCancelled = true;
        _streamBuffering = false;
        _state = VLCState.Stopped;
        _canSeek = false;
        _switching = false;
        Notify(string.Empty);
        await StopNativeAsync();
    }

    private async void RequestOpen(string? path, Uri? uri, string? title, string? artist, long resumeAt)
    {
        // Giữ bộ phát duy nhất để thanh phát và cửa sổ video dùng chung trạng thái.
        var request = ++_request;
        PositionLeaving?.Invoke(this, EventArgs.Empty);
        _switching = true;
        await StopNativeAsync();
        if (_disposed || request != _request)
            return;

        _switching = false;
        _path = path;
        _stream = uri;
        _streamVideo = uri is not null && IsVideoAddress(uri);
        _streamStopped = false;
        _streamCancelled = false;
        _streamBuffering = uri is not null;
        _lastStreamMovement = Stopwatch.GetTimestamp();
        _resumeAt = Math.Max(0, resumeAt);
        _displayTitle = title;
        _artist = artist;
        _elapsed = 0;
        _duration = 0;
        _canSeek = false;
        _openFailed = false;
        HasStarted = false;
        _pauseWhenReady = false;
        _state = uri is null ? VLCState.NothingSpecial : VLCState.Opening;
        Player.AspectRatio = null;
        Player.SetRate(1);

        if (uri is not null)
        {
            using var media = new Media(_engine, uri, ":network-caching=1200");
            _openFailed = !Player.Play(media);
        }
        else if (path is not null && File.Exists(path))
        {
            using var media = new Media(_engine, path, FromType.FromPath);
            _openFailed = !Player.Play(media);
        }
        else
        {
            _openFailed = true;
        }

        // Phát thông báo sau khi tên tệp, trạng thái và vị trí đã đổi cùng nhau.
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
        TrackChanged?.Invoke(this, EventArgs.Empty);
        if (_openFailed)
            PlaybackFailed?.Invoke(this, EventArgs.Empty);
    }

    public void TogglePlay()
    {
        if (!HasMedia || _switching || !_nativeStop.IsCompleted)
            return;

        if (CanRetryStream)
        {
            RetryStream();
            return;
        }
        switch (Player.State)
        {
            case VLCState.Playing:
                Player.SetPause(true);
                break;
            case VLCState.Paused:
                Player.SetPause(false);
                break;
            case VLCState.Opening:
            case VLCState.Buffering:
                break;
            default:
                if (_stream is { } uri) OpenStream(uri);
                else if (_path is { } path) Open(path, _displayTitle, _artist, _state == VLCState.Stopped ? _elapsed : 0);
                break;
        }
    }

    public void Pause()
    {
        if (_switching || !_nativeStop.IsCompleted) return;
        if (Player.State == VLCState.Playing)
            Player.SetPause(true);
        else if (Player.State is VLCState.Opening or VLCState.Buffering)
            _pauseWhenReady = true;
    }

    public void Resume()
    {
        _pauseWhenReady = false;
        if (HasMedia && !_switching && _nativeStop.IsCompleted &&
            (CanRetryStream || Player.State is not (VLCState.Playing or VLCState.Opening or VLCState.Buffering)))
            TogglePlay();
    }

    public IReadOnlyList<Music.AudioDevice> AudioDevices() =>
        (_engine.AudioOutputDevices("mmdevice") ?? []).Where(device => !string.IsNullOrEmpty(device.DeviceIdentifier))
        .DistinctBy(device => device.DeviceIdentifier).Select(device => new Music.AudioDevice(device.DeviceIdentifier, device.Description)).ToList();

    public void ChooseOutput(string? device)
    {
        _output = device;
        if (!_nativeStop.IsCompleted) return;
        // LibVLC 3 nhận NULL để quay về thiết bị mặc định hoặc chọn trên mô-đun đang chạy.
        Player.SetOutputDevice(deviceId: device!, module: "mmdevice");
        if (!_switching && Player.State is (VLCState.Playing or VLCState.Paused))
            Player.SetOutputDevice(deviceId: device!);
    }

    public bool ApplyEqualizer(bool enabled, IReadOnlyList<float> gain, float preamp)
    {
        if (!enabled)
            return Player.UnsetEqualizer();
        using var equalizer = new Equalizer();
        equalizer.SetPreamp(preamp);
        for (uint i = 0; i < Math.Min(equalizer.BandCount, gain.Count); i++)
            equalizer.SetAmp(gain[(int)i], i);
        return Player.SetEqualizer(equalizer);
    }

    public void Seek(double position)
    {
        if (!_canSeek || _switching) return;
        SeekTo((long)(_duration * Math.Clamp(position, 0, 1)));
    }

    public void SeekBy(TimeSpan offset)
    {
        if (_duration > 0)
            Seek((_elapsed + offset.TotalMilliseconds) / _duration);
    }

    public void RestartVideo()
    {
        if (!IsVideo) return;
        if (_canSeek)
        {
            SeekTo(0);
            Resume();
        }
        else if (_path is { } path) Open(path, _displayTitle, _artist);
        else if (_stream is { } uri) OpenStream(uri);
    }

    public Task CloseVideoAsync() => IsVideo ? StopAsync() : Task.CompletedTask;

    public Task StopAsync()
    {
        ++_request;
        PositionLeaving?.Invoke(this, EventArgs.Empty);
        _switching = false;
        _state = VLCState.Stopped;
        _canSeek = false;
        _streamBuffering = false;
        Notify(string.Empty);
        return StopNativeAsync();
    }

    private Task StopNativeAsync()
    {
        if (!_nativeStop.IsCompleted) return _nativeStop;
        if (_stream is not null)
        {
            // Tắt luồng mạng trên worker vì VLC 3 có thể chờ I/O khi Stop.
            if (!_streamStopped)
            {
                _streamStopped = true;
                _nativeStop = Task.Run(Player.Stop);
            }
        }
        else Player.Stop();
        return _nativeStop;
    }

    private void SeekTo(long milliseconds)
    {
        _elapsed = milliseconds;
        Player.Time = milliseconds;
        Notify(nameof(ElapsedMs));
        Notify(nameof(ElapsedText));
        Notify(nameof(Progress));
    }

    private void OnRefresh(object? sender, EventArgs e)
    {
        if (!HasMedia || _openFailed || _switching || !_nativeStop.IsCompleted || _streamStopped)
            return;

        var state = Player.State;
        var elapsed = Player.Time;
        var duration = Player.Length;
        if (_stream is not null && !RefreshStream(state, elapsed, duration)) return;
        var changed = _state != state;
        if (changed)
        {
            _state = state;
            if (state == VLCState.Playing)
            {
                Player.Volume = _volume;
                if (_output is not null)
                    Player.SetOutputDevice(deviceId: _output);
                if (_pauseWhenReady)
                {
                    _pauseWhenReady = false;
                    Player.SetPause(true);
                }
            }

            Notify(nameof(IsPlaying));
            Notify(nameof(PlayGlyph));
            Notify(nameof(PlayLabel));
            Notify(nameof(Status));
            Notify(nameof(CanControlVideo));
            Notify(nameof(CanRestartVideo));
            Notify(nameof(CanCancelStream));
            Notify(nameof(HasStreamNotice));
        }

        var canSeek = duration > 0 && Player.IsSeekable && state is (VLCState.Playing or VLCState.Paused);
        if (_canSeek != canSeek)
        {
            _canSeek = canSeek;
            Notify(nameof(CanSeek));
            Notify(nameof(CanRestartVideo));
        }

        if (state == VLCState.Ended)
            elapsed = Math.Max(_duration, duration);

        if (canSeek && _resumeAt > 0)
        {
            // Chờ demuxer có chiều dài và cho phép tua trước khi khôi phục vị trí.
            if (_resumeAt < duration - 500)
            {
                Player.Time = _resumeAt;
                elapsed = _resumeAt;
            }
            _resumeAt = 0;
        }
        if (elapsed >= 0 && _elapsed != elapsed)
        {
            _elapsed = elapsed;
            Notify(nameof(ElapsedText));
            Notify(nameof(ElapsedMs));
            Notify(nameof(Progress));
        }
        if (duration > 0 && _duration != duration)
        {
            _duration = duration;
            Notify(nameof(DurationText));
            Notify(nameof(Progress));
        }

        // Thông báo sau khi đã cập nhật thời gian vì hàng đợi có thể mở ngay bài kế tiếp.
        if (changed && state == VLCState.Playing && !HasStarted)
        {
            HasStarted = true;
            Notify(nameof(CanControlVideo));
            PlaybackStarted?.Invoke(this, EventArgs.Empty);
        }
        if (changed && state == VLCState.Paused) PositionLeaving?.Invoke(this, EventArgs.Empty);
        if (changed && state == VLCState.Ended) PlaybackEnded?.Invoke(this, EventArgs.Empty);
        if (changed && state == VLCState.Error) PlaybackFailed?.Invoke(this, EventArgs.Empty);
    }

    private bool RefreshStream(VLCState state, long elapsed, long duration)
    {
        if (elapsed >= 0 && elapsed != _elapsed || state == VLCState.Paused)
            _lastStreamMovement = Stopwatch.GetTimestamp();

        var idle = Stopwatch.GetElapsedTime(_lastStreamMovement);
        var length = Math.Max(duration, _duration);
        var prematureEnd = state == VLCState.Ended && (!HasStarted ||
            (length > 0 ? length - _elapsed > Math.Min(2000, length / 10) :
                _stream!.AbsolutePath.EndsWith(".m3u8", StringComparison.OrdinalIgnoreCase)));
        if (state == VLCState.Error || prematureEnd || state is not (VLCState.Paused or VLCState.Ended) &&
            idle >= TimeSpan.FromSeconds(12))
        {
            _state = VLCState.Error;
            _openFailed = true;
            _streamBuffering = false;
            _canSeek = false;
            Notify(string.Empty);
            PlaybackFailed?.Invoke(this, EventArgs.Empty);
            _ = StopNativeAsync();
            return false;
        }

        var buffering = state is VLCState.Opening or VLCState.Buffering ||
            state is not (VLCState.Paused or VLCState.Ended) && (!HasStarted && elapsed <= 0 || idle >= TimeSpan.FromSeconds(3));
        if (_streamBuffering != buffering)
        {
            _streamBuffering = buffering;
            Notify(nameof(Status));
            Notify(nameof(CanCancelStream));
            Notify(nameof(HasStreamNotice));
        }
        return true;
    }

    private static string FormatTime(long milliseconds)
    {
        var time = TimeSpan.FromMilliseconds(Math.Max(0, milliseconds));
        return time.TotalHours >= 1 ? $"{(int)time.TotalHours}:{time:mm\\:ss}" : time.ToString(@"m\:ss");
    }

    private void Notify([CallerMemberName] string? property = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(property));

    public void Dispose()
    {
        if (_disposed)
            return;

        _disposed = true;
        _refreshTimer.Stop();
        _refreshTimer.Tick -= OnRefresh;
        ++_request;
        _nativeStop.GetAwaiter().GetResult();
        Player.Stop();
        Player.Dispose();
        _engine.Dispose();
    }
}
