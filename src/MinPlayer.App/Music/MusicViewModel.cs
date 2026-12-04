using System.ComponentModel;
using System.IO;
using System.Runtime.CompilerServices;
using System.Windows.Threading;
using Microsoft.Data.Sqlite;
using MinPlayer.App.Library;

namespace MinPlayer.App.Music;

internal sealed record AudioDevice(string Id, string Name)
{
    public override string ToString() => Name;
}

internal sealed record QueueRow(QueueSong Song, bool Active)
{
    public string Slot => Song.Slot;
    public string Title => Song.Title;
    public string Detail => Song.Detail;
    public override string ToString() => Title;
}

internal sealed class AudioBand(string frequency, float initial, Action modified) : INotifyPropertyChanged
{
    private float _gain = initial;
    public event PropertyChangedEventHandler? PropertyChanged;
    public string Frequency => frequency;
    public float Gain
    {
        get => _gain;
        set
        {
            var gain = Math.Clamp(value, -12, 12);
            if (_gain == gain) return;
            _gain = gain;
            PropertyChanged?.Invoke(this, new(nameof(Gain)));
            modified();
        }
    }
}

internal sealed class MusicViewModel : INotifyPropertyChanged, IDisposable
{
    private static readonly string[] Frequencies = ["31 Hz", "63 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz"];
    private static readonly AudioDevice WindowsDefault = new("", "Mặc định của Windows");
    private static readonly IReadOnlyDictionary<string, float[]> PresetShapes = new Dictionary<string, float[]>
    {
        ["Phẳng"] = new float[10], ["Bass"] = [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
        ["Giọng hát"] = [-2, -2, -1, 0, 2, 3, 4, 2, 0, -1], ["Rock"] = [3, 4, 2, -1, -1, 1, 3, 4, 3, 2]
    };
    private readonly LibraryRepository _repository;
    private readonly PlaybackSession _playback;
    private readonly Action<MediaItem> _play;
    private readonly TimeProvider _clock;
    private readonly Dispatcher _dispatcher = Dispatcher.CurrentDispatcher;
    private readonly DispatcherTimer _tick;
    private readonly DispatcherTimer _equalizerDebounce;
    private readonly HashSet<string> _failed = new(StringComparer.Ordinal);
    private MusicQueue _queue;
    private MusicPreferences _preferences;
    private PlaylistSummary? _selectedPlaylist;
    private IReadOnlyList<PlaylistTrack> _playlistTracks = [];
    private IReadOnlyList<PlaylistSummary> _playlists = [];
    private IReadOnlyList<MediaItem> _favorites = [];
    private IReadOnlyList<MusicHistory> _history = [];
    private IReadOnlyList<QueueRow> _queueRows = [];
    private IReadOnlyList<AudioDevice> _devices = [WindowsDefault];
    private IReadOnlyList<LyricLine> _lyrics = [];
    private LyricLine? _activeLyric;
    private MediaItem? _playing;
    private int _lyricLoad;
    private int _devicePoll;
    private DateTimeOffset? _stopAt;
    private bool _recorded;
    private bool _disposed;
    private bool _applyingPreset;
    private string _message = "";

    public MusicViewModel(LibraryRepository repository, PlaybackSession playback, Action<MediaItem> play, TimeProvider? clock = null)
    {
        _repository = repository;
        _playback = playback;
        _play = play;
        _clock = clock ?? TimeProvider.System;
        var restored = repository.RestoreMusic();
        _preferences = restored.Preferences;
        _queue = new MusicQueue(restored.Queue, restored.Preferences.Cursor);
        _queue.ResetShuffle();
        Bands = Frequencies.Select((frequency, index) => new AudioBand(frequency,
            _preferences.Gain is { } gains && index < gains.Length ? gains[index] : 0, ScheduleEqualizer)).ToList();

        _tick = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        _tick.Tick += OnTick;
        _tick.Start();
        _equalizerDebounce = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(180) };
        _equalizerDebounce.Tick += OnEqualizerTick;
        _playback.TrackChanged += OnTrackChanged;
        _playback.PlaybackStarted += OnPlaybackStarted;
        _playback.PlaybackEnded += OnPlaybackEnded;
        _playback.PlaybackFailed += OnPlaybackFailed;
        _playback.PropertyChanged += OnPlaybackPropertyChanged;
        RefreshCollections();
        PublishQueue();
        UpdateDevices();
        _playback.ChooseOutput(_preferences.Output);
        _playback.ApplyEqualizer(_preferences.Equalizer, Bands.Select(band => band.Gain).ToList(), _preferences.Preamp);
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    public IReadOnlyList<PlaylistSummary> Playlists => _playlists;
    public IReadOnlyList<PlaylistTrack> PlaylistTracks => _playlistTracks;
    public IReadOnlyList<MediaItem> Favorites => _favorites;
    public IReadOnlyList<MediaItem> FavoriteHighlights => _favorites.Take(3).ToList();
    public bool HasFavorites => _favorites.Count > 0;
    public IReadOnlyList<MusicHistory> History => _history;
    public IReadOnlyList<QueueRow> Queue => _queueRows;
    public bool HasQueue => _queueRows.Count > 0;
    public bool CanTransport => _playback.HasMedia || HasQueue;
    public bool CanStep => _playback.IsVideo || _playback.IsStream ? _playback.CanSeek : HasQueue;
    public string TransportTitle => Current?.Title ?? _playback.Title;
    public string TransportArtist => Current is { Artist.Length: > 0 } track ? track.Artist : _playback.MediaType;
    public bool HasPlaylist => _selectedPlaylist is not null;
    public bool HasPlaylistTracks => _playlistTracks.Count > 0;
    public MediaItem? Current => _playing ?? (!_playback.HasMedia ? _queue.Current?.Track : null);
    public bool HasTrack => Current is not null;
    public string DisplayTitle => Current?.Title ?? (_playback.HasMedia ? _playback.Title : "Chưa phát nhạc");
    public string DisplayArtist => Current?.Artist ?? (_playback.HasMedia ? _playback.MediaType : "Mở tệp nhạc hoặc chọn từ thư viện.");
    public string TrackFormat => Current?.Format ?? "";
    public string? Artwork => Current?.Artwork;
    public bool IsFavorite => Current is { } track && _favorites.Any(item => item.Id == track.Id);
    public string FavoriteLabel => IsFavorite ? "Bỏ yêu thích" : "Yêu thích";
    public IReadOnlyList<LyricLine> LyricLines => _lyrics;
    public LyricLine? ActiveLyric => _activeLyric;
    public bool HasLyrics => _lyrics.Count > 0;
    public string LyricStatus => HasLyrics ? "Đồng bộ theo vị trí phát" : "Chọn tệp LRC hoặc đặt cùng tên cạnh tệp nhạc.";
    public bool IsVideo => _playback.IsVideo;
    public bool Shuffle => _preferences.Shuffle;
    public string ShuffleLabel => Shuffle ? "Trộn bài đang bật" : "Trộn bài";
    public string RepeatLabel => _preferences.Repeat switch { RepeatMode.All => "Lặp tất cả", RepeatMode.One => "Lặp một bài", _ => "Tắt lặp" };
    public bool RepeatEnabled => _preferences.Repeat != RepeatMode.Off;
    public IReadOnlyList<AudioBand> Bands { get; }
    public IReadOnlyList<string> Presets { get; } = [.. PresetShapes.Keys, "Tùy chỉnh"];
    public string SelectedPreset
    {
        get => PresetShapes.FirstOrDefault(pair => -Math.Max(0, pair.Value.Max()) == Preamp &&
            Bands.Select(band => band.Gain).SequenceEqual(pair.Value)).Key ?? "Tùy chỉnh";
        set
        {
            if (value is not null && value != SelectedPreset && PresetShapes.ContainsKey(value)) ApplyPreset(value);
        }
    }
    public IReadOnlyList<AudioDevice> Devices => _devices;
    public bool HasSleepTimer => _stopAt.HasValue;
    public string SleepLabel => _stopAt is { } time ? $"Còn {Math.Max(0, Math.Ceiling((time - _clock.GetUtcNow()).TotalMinutes))} phút" : "Chưa hẹn giờ";
    public string Message => _message;
    public bool HasMessage => _message.Length > 0;

    public PlaylistSummary? SelectedPlaylist
    {
        get => _selectedPlaylist;
        set
        {
            if (value?.Id == _selectedPlaylist?.Id) return;
            _selectedPlaylist = value;
            RefreshPlaylistTracks();
        }
    }

    public bool EqualizerEnabled
    {
        get => _preferences.Equalizer;
        set
        {
            if (value == EqualizerEnabled) return;
            _preferences = _preferences with { Equalizer = value };
            Changed();
            ApplyEqualizer();
        }
    }

    public float Preamp
    {
        get => _preferences.Preamp;
        set
        {
            if (value == Preamp) return;
            _preferences = _preferences with { Preamp = Math.Clamp(value, -12, 12) };
            Changed();
            ScheduleEqualizer();
        }
    }

    public string Output
    {
        get => _preferences.Output ?? string.Empty;
        set
        {
            if (value is null || value == Output || !_devices.Any(device => device.Id == value)) return;
            _preferences = _preferences with { Output = value.Length == 0 ? null : value };
            _playback.ChooseOutput(_preferences.Output);
            Save();
            Changed();
        }
    }

    public void RefreshCollections(long? selectPlaylist = null)
    {
        TryDatabase(() =>
        {
            var selectedId = selectPlaylist ?? _selectedPlaylist?.Id;
            _playlists = _repository.Playlists();
            _selectedPlaylist = _playlists.FirstOrDefault(list => list.Id == selectedId) ?? _playlists.FirstOrDefault();
            _favorites = _repository.Favorites();
            _history = _repository.RecentMusic();
            Changed(nameof(Playlists));
            NotifyFavorites();
            Changed(nameof(History));
            RefreshPlaylistTracks();
            NotifyCurrent();
        });
    }

    public void RefreshCatalog()
    {
        TryDatabase(() =>
        {
            var stored = _repository.RestoreMusic();
            _queue = new MusicQueue(stored.Queue, _queue.Cursor);
            _queue.ResetShuffle();
            AttachCurrent();
            PublishQueue();
            RefreshCollections();
        });
    }

    public void AdoptOpenedTracks(IReadOnlyList<MediaItem> tracks)
    {
        if (_playback.CurrentPath is not { } path || _playback.IsVideo) return;
        var index = tracks.ToList().FindIndex(track => string.Equals(track.Path, path, StringComparison.OrdinalIgnoreCase));
        if (index < 0) return;
        _queue.Reset(tracks, index);
        SaveQueue();
        AttachCurrent();
    }

    public void RegisterPlaylist(string name, IEnumerable<long>? tracks = null) =>
        TryDatabase(() => RefreshCollections(_repository.CreatePlaylist(name, tracks)));

    public void RenamePlaylist(string name)
    {
        if (_selectedPlaylist is { } list) TryDatabase(() => { _repository.RenamePlaylist(list.Id, name); RefreshCollections(list.Id); });
    }

    public void DeletePlaylist()
    {
        if (_selectedPlaylist is { } list) TryDatabase(() => { _repository.DeletePlaylist(list.Id); RefreshCollections(); });
    }

    public void AddToPlaylist(MediaItem track, PlaylistSummary list)
    {
        if (track.Kind != MediaKind.Music) return;
        TryDatabase(() => { _repository.AddToPlaylist(list.Id, track.Id); RefreshCollections(list.Id); SetMessage("Đã thêm bài hát vào playlist."); });
    }

    public void RemoveFromPlaylist(PlaylistTrack entry) =>
        TryDatabase(() => { _repository.RemovePlaylistEntry(entry.EntryId); RefreshCollections(); });

    public void ToggleFavorite(MediaItem? track)
    {
        if (track is not { Kind: MediaKind.Music }) return;
        TryDatabase(() =>
        {
            _repository.SetFavorite(track.Id, !_favorites.Any(item => item.Id == track.Id));
            _favorites = _repository.Favorites();
            NotifyFavorites();
            NotifyCurrent();
        });
    }

    public void PlayTracks(IReadOnlyList<MediaItem> tracks, int index = 0)
    {
        if (tracks.Count == 0) return;
        _failed.Clear();
        var song = _queue.Reset(tracks, Math.Clamp(index, 0, tracks.Count - 1));
        SaveQueue();
        if (song is not null && !PlaySong(song))
            Step(1, automatic: false, keepFailures: true);
    }

    public void PlayFromPlaylist(PlaylistTrack? entry = null)
    {
        var index = entry is null ? 0 : _playlistTracks.ToList().FindIndex(track => track.EntryId == entry.EntryId);
        PlayTracks(_playlistTracks.Select(track => track.Track).ToList(), index);
    }

    public void Append(MediaItem track)
    {
        if (track.Kind != MediaKind.Music) return;
        _queue.Append(track);
        SaveQueue();
        SetMessage("Đã thêm vào hàng đợi.");
    }

    public void Move(QueueRow row, int target)
    {
        if (_queue.Move(row.Slot, target)) SaveQueue();
    }

    public void Remove(QueueRow row)
    {
        _queue.Remove(row.Slot);
        SaveQueue();
    }

    public void PlayQueueRow(QueueRow row)
    {
        _failed.Clear();
        if (!PlaySong(row.Song)) Step(1, automatic: false, keepFailures: true);
    }

    public void PlayRestored()
    {
        _failed.Clear();
        if (_queue.Current is not { } current || !PlaySong(current))
            Step(1, automatic: false, keepFailures: true);
    }

    public void Step(int direction, bool automatic = false, bool keepFailures = false)
    {
        if (!keepFailures) _failed.Clear();
        for (var attempt = 0; attempt < _queue.Items.Count; attempt++)
        {
            var item = _queue.Advance(direction, automatic, Shuffle, _preferences.Repeat, _failed);
            if (item is null || PlaySong(item)) return;
        }
    }

    public void ToggleShuffle()
    {
        _preferences = _preferences with { Shuffle = !Shuffle };
        _queue.ResetShuffle();
        Save();
        Changed(nameof(Shuffle));
        Changed(nameof(ShuffleLabel));
    }

    public void CycleRepeat()
    {
        _preferences = _preferences with { Repeat = (RepeatMode)(((int)_preferences.Repeat + 1) % 3) };
        Save();
        Changed(nameof(RepeatLabel));
        Changed(nameof(RepeatEnabled));
    }

    public void SetSleep(int minutes)
    {
        _stopAt = minutes > 0 ? _clock.GetUtcNow().AddMinutes(minutes) : null;
        Changed(nameof(HasSleepTimer));
        Changed(nameof(SleepLabel));
    }

    public void ApplyPreset(string preset)
    {
        if (!PresetShapes.TryGetValue(preset, out var gains)) return;
        // Cập nhật cả cấu hình một lượt để phần chọn preset không nhảy qua trạng thái trung gian.
        _applyingPreset = true;
        try
        {
            for (var index = 0; index < Bands.Count; index++) Bands[index].Gain = gains[index];
            Preamp = -Math.Max(0, gains.Max());
            EqualizerEnabled = true;
        }
        finally { _applyingPreset = false; }
        ScheduleEqualizer();
    }

    public async Task LoadLyricsAsync(string path, bool explicitLoad = true)
    {
        var request = ++_lyricLoad;
        try
        {
            var lines = await Task.Run(() => Lyrics.Load(path));
            if (_disposed || request != _lyricLoad) return;
            _lyrics = lines;
            Changed(nameof(LyricLines));
            Changed(nameof(HasLyrics));
            Changed(nameof(LyricStatus));
            RefreshActiveLyric();
            if (explicitLoad && lines.Count == 0) SetMessage("Tệp LRC không có mốc thời gian hợp lệ.");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or ArgumentException)
        {
            if (explicitLoad && request == _lyricLoad) SetMessage("Không thể đọc tệp LRC đã chọn.");
        }
    }

    public void SetMessage(string message)
    {
        _message = message;
        Changed(nameof(Message));
        Changed(nameof(HasMessage));
    }

    private bool PlaySong(QueueSong song)
    {
        MediaItem? track = null;
        TryDatabase(() => track = _repository.FindTrack(song.Track.Id));
        if (track is not { IsReady: true } || !File.Exists(track.Path))
        {
            _failed.Add(song.Slot);
            if (track is { IsReady: true } missing) TryDatabase(() => _repository.MarkMissing(missing.Id));
            SetMessage("Một tệp trong hàng đợi không còn ở vị trí đã lưu.");
            return false;
        }
        _queue.Select(song);
        Save();
        PublishQueue();
        _play(track);
        return true;
    }

    private void RefreshPlaylistTracks()
    {
        _playlistTracks = _selectedPlaylist is { } list ? _repository.TracksInPlaylist(list.Id) : [];
        Changed(nameof(SelectedPlaylist));
        Changed(nameof(PlaylistTracks));
        Changed(nameof(HasPlaylist));
        Changed(nameof(HasPlaylistTracks));
    }

    private void AttachCurrent()
    {
        if (_playback.CurrentPath is { } path && !_playback.IsVideo)
        {
            TryDatabase(() => _playing = _repository.Find(path));
            if (_playback.HasStarted) RecordCurrent();
        }
        NotifyCurrent();
    }

    private void OnTrackChanged(object? sender, EventArgs e)
    {
        _recorded = false;
        _playing = null;
        _lyrics = [];
        ++_lyricLoad;
        RefreshActiveLyric();
        AttachCurrent();
        Changed(nameof(LyricLines));
        Changed(nameof(HasLyrics));
        Changed(nameof(LyricStatus));
        if (_playback.CurrentPath is { } path && !_playback.IsVideo)
            _ = LoadLyricsAsync(Path.ChangeExtension(path, ".lrc"), explicitLoad: false);
    }

    private void OnPlaybackStarted(object? sender, EventArgs e)
    {
        _failed.Clear();
        AttachCurrent();
    }

    private void RecordCurrent()
    {
        if (_recorded || _playing is null) return;
        TryDatabase(() =>
        {
            _repository.NoteMusicPlayed(_playing.Id);
            _recorded = true;
            _history = _repository.RecentMusic();
            Changed(nameof(History));
        });
    }

    private void OnPlaybackEnded(object? sender, EventArgs e)
    {
        if (PlayingFromQueue()) Step(1, automatic: true);
    }

    private void OnPlaybackFailed(object? sender, EventArgs e)
    {
        if (!PlayingFromQueue() || _queue.Current is not { } item) return;
        var path = _playback.CurrentPath;
        _failed.Add(item.Slot);
        _ = _dispatcher.BeginInvoke(() =>
        {
            if (!_disposed && path == _playback.CurrentPath && _queue.Cursor == item.Slot)
                Step(1, automatic: true, keepFailures: true);
        });
    }

    private bool PlayingFromQueue() => !_playback.IsVideo && _queue.Current is { } item &&
        string.Equals(item.Track.Path, _playback.CurrentPath, StringComparison.OrdinalIgnoreCase);

    private void OnPlaybackPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(PlaybackSession.ElapsedMs)) RefreshActiveLyric();
        if (string.IsNullOrEmpty(e.PropertyName) || e.PropertyName == nameof(PlaybackSession.CanSeek))
        {
            Changed(nameof(CanStep));
            Changed(nameof(CanTransport));
        }
    }

    private void RefreshActiveLyric()
    {
        var active = Lyrics.At(_lyrics, _playback.ElapsedMs);
        if (active == _activeLyric) return;
        _activeLyric = active;
        Changed(nameof(ActiveLyric));
    }

    private void NotifyCurrent()
    {
        foreach (var name in new[] { nameof(Current), nameof(HasTrack), nameof(DisplayTitle), nameof(DisplayArtist), nameof(TrackFormat),
                     nameof(Artwork), nameof(IsFavorite), nameof(FavoriteLabel), nameof(IsVideo), nameof(CanTransport), nameof(CanStep),
                     nameof(TransportTitle), nameof(TransportArtist) }) Changed(name);
    }

    private void NotifyFavorites()
    {
        Changed(nameof(Favorites));
        Changed(nameof(FavoriteHighlights));
        Changed(nameof(HasFavorites));
    }

    private void PublishQueue()
    {
        _queueRows = _queue.Items.Select(item => new QueueRow(item, item.Slot == _queue.Cursor)).ToList();
        Changed(nameof(Queue));
        Changed(nameof(HasQueue));
        NotifyCurrent();
    }

    private void SaveQueue() { Save(includeQueue: true); PublishQueue(); }
    private void Save(bool includeQueue = false) => TryDatabase(() =>
    {
        _preferences = _preferences with { Cursor = _queue.Cursor };
        _repository.SaveMusic(_preferences, includeQueue ? _queue.Items : null);
    });

    private void ScheduleEqualizer()
    {
        if (_applyingPreset) return;
        Changed(nameof(SelectedPreset));
        _equalizerDebounce.Stop();
        _equalizerDebounce.Start();
    }

    private void OnEqualizerTick(object? sender, EventArgs e) => ApplyEqualizer();

    private void ApplyEqualizer()
    {
        _equalizerDebounce.Stop();
        var gains = Bands.Select(band => band.Gain).ToArray();
        _preferences = _preferences with { Gain = gains };
        if (!_playback.ApplyEqualizer(EqualizerEnabled, gains, Preamp)) SetMessage("Không thể áp dụng EQ vào bộ phát.");
        Save();
    }

    private void OnTick(object? sender, EventArgs e)
    {
        if (++_devicePoll >= 3) { _devicePoll = 0; UpdateDevices(); }
        if (_stopAt is not { } time) return;
        if (time <= _clock.GetUtcNow())
        {
            _playback.Pause();
            SetSleep(0);
            SetMessage("Đã tạm dừng theo hẹn giờ.");
        }
        else Changed(nameof(SleepLabel));
    }

    internal void UpdateDevices()
    {
        var available = new[] { WindowsDefault }.Concat(_playback.AudioDevices()).DistinctBy(device => device.Id).ToList();
        if (!_devices.SequenceEqual(available))
        {
            _devices = available;
            Changed(nameof(Devices));
            Changed(nameof(Output));
        }
        if (_preferences.Output is { } output && !_devices.Any(device => device.Id == output))
        {
            Output = "";
            SetMessage("Thiết bị đã ngắt kết nối. Đã chuyển về mặc định của Windows.");
        }
    }

    private void TryDatabase(Action action)
    {
        try { action(); }
        catch (SqliteException) { SetMessage("Không thể cập nhật dữ liệu nhạc. Hãy thử lại."); }
    }

    private void Changed([CallerMemberName] string? property = null) => PropertyChanged?.Invoke(this, new(property));

    public void Dispose()
    {
        _disposed = true;
        if (_equalizerDebounce.IsEnabled) ApplyEqualizer();
        _equalizerDebounce.Stop();
        _tick.Stop();
        _playback.TrackChanged -= OnTrackChanged;
        _playback.PlaybackStarted -= OnPlaybackStarted;
        _playback.PlaybackEnded -= OnPlaybackEnded;
        _playback.PlaybackFailed -= OnPlaybackFailed;
        _playback.PropertyChanged -= OnPlaybackPropertyChanged;
    }
}
