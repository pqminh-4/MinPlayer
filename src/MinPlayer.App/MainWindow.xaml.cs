using System.IO;
using System.Diagnostics;
using System.Windows;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Interop;
using Microsoft.Win32;
using Microsoft.Data.Sqlite;
using MinPlayer.App.Library;
using MinPlayer.App.Music;

namespace MinPlayer.App;

public partial class MainWindow : Window
{
    public static readonly DependencyProperty CompactRailProperty = DependencyProperty.Register(
        nameof(CompactRail), typeof(bool), typeof(MainWindow), new PropertyMetadata(false));

    public static IValueConverter BooleanVisibility { get; } = new BooleanToVisibilityConverter();

    private readonly PlaybackSession _playback;
    private readonly LibraryViewModel _library;
    private readonly MusicViewModel _music;
    private readonly MusicDialogs _dialogs;
    private Button _selectedPage;
    private CinemaWindow? _cinema;
    private MediaKeys? _mediaKeys;
    private long _lastSavedVideo;
    private bool _closing;
    private CancellationTokenSource? _updateRequest;
    private Uri? _availableUpdate;

    public MainWindow()
    {
        InitializeComponent();
        InstalledVersionText.Text = $"Phiên bản hiện tại {ReleaseCheck.InstalledVersion}";
        _selectedPage = HomeButton;
        _playback = new PlaybackSession();
        var dataDirectory = Environment.GetEnvironmentVariable("MINPLAYER_DATA_DIRECTORY") ??
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "MinPlayer");
        _library = new LibraryViewModel(dataDirectory);
        _music = new MusicViewModel(_library.Repository, _playback, PlayMusicTrack);
        _dialogs = new MusicDialogs(MusicDialogHost, WorkspaceSurface);
        LibraryContent.DataContext = _library;
        LibraryContent.ItemRequested += LibraryItemRequested;
        LibraryContent.MusicRequested += LibraryMusicRequested;
        LibraryContent.PlayMusicRequested += PlayAllLibraryRequested;
        NowPlayingView.DataContext = _music;
        NowPlayingView.AddPlaylistRequested += async (_, item) => await AddTrackToPlaylistAsync(item);
        NowPlayingView.CinemaRequested += (_, _) => ShowCinema();
        PlaylistView.DataContext = _music;
        PlaylistView.Library = _library;
        PlaylistView.Dialogs = _dialogs;
        PlaylistView.BrowseLibraryRequested += (_, _) =>
        {
            Navigate_Click(MusicLibraryButton, new RoutedEventArgs());
            _music.SetMessage("Mở menu của bài hát để thêm vào playlist đã chọn.");
        };
        DataContext = _playback;
        _playback.TrackChanged += (_, _) =>
        {
            if (!_playback.IsVideo) _cinema?.Close();
        };
        _playback.PositionLeaving += (_, _) => SaveVideoProgress(refresh: true);
        _playback.PlaybackEnded += (_, _) => SaveVideoProgress(refresh: true);
        _playback.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(PlaybackSession.ElapsedMs) &&
                Stopwatch.GetElapsedTime(_lastSavedVideo) >= TimeSpan.FromSeconds(5))
                SaveVideoProgress(refresh: false);
        };

        StateChanged += (_, _) => MaximizeButton.Content = WindowState == WindowState.Maximized ? "\uE923" : "\uE922";
        ContentRendered += OpenStartupFile;
        SourceInitialized += (_, _) => _mediaKeys = MediaKeys.Attach(new WindowInteropHelper(this).Handle, _playback, _music, TransportPlayback);
    }

    public bool CompactRail
    {
        get => (bool)GetValue(CompactRailProperty);
        private set => SetValue(CompactRailProperty, value);
    }

    private async void OpenStartupFile(object? sender, EventArgs e)
    {
        ContentRendered -= OpenStartupFile;
        RefreshContinueWatching();
        var files = Environment.GetCommandLineArgs().Skip(1).Where(path => MediaFiles.KindOf(path) is not null && File.Exists(path)).ToArray();
        if (files.Length > 0)
            await OpenFilesAsync(files);
        else
        {
            await _library.RefreshAsync();
            await _library.CheckOfflineRootsAsync();
        }
    }

    private async void OpenFile_Click(object sender, RoutedEventArgs e) => await PickFileAsync();
    private async void OpenUrl_Click(object sender, RoutedEventArgs e) => await PickUrlAsync();
    private async void ShuffleLibrary_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var tracks = await _library.MusicSelectionAsync(allReady: true);
            if (!IsLoaded || _closing || tracks.Count == 0) return;
            if (!_music.Shuffle) _music.ToggleShuffle();
            _music.PlayTracks(tracks, Random.Shared.Next(tracks.Count));
        }
        catch (SqliteException) { _library.SetStatus("Không thể đọc danh sách bài hát."); }
    }

    private async Task PickUrlAsync()
    {
        if (await _dialogs.UrlAsync() is not { } uri || !IsLoaded || _closing) return;
        if (PlaybackSession.IsVideoAddress(uri)) ShowCinema();
        _playback.OpenStream(uri);
    }

    private void RetryStream_Click(object sender, RoutedEventArgs e) => _playback.RetryStream();
    private async void CancelStream_Click(object sender, RoutedEventArgs e) => await _playback.CancelStreamAsync();

    private async Task PickFileAsync()
    {
        if (!_library.CanImport) return;
        var dialog = new OpenFileDialog
        {
            Title = "Mở tệp nhạc hoặc phim",
            Filter = "Tệp nhạc và phim|" + MediaFiles.Patterns,
            Multiselect = true
        };
        if (dialog.ShowDialog(this) == true)
            await OpenFilesAsync(dialog.FileNames);
    }

    private async Task OpenFilesAsync(IReadOnlyList<string> files, IReadOnlyList<string>? folders = null)
    {
        var first = files.FirstOrDefault();
        if (first is not null)
            OpenMediaFile(first);
        await _library.ImportAsync(files, folders ?? [], first);
        if (first is not null && MediaFiles.KindOf(first) == MediaKind.Film && IsLoaded)
            SaveVideoProgress(refresh: true);
        if (first is not null && MediaFiles.KindOf(first) == MediaKind.Music && IsLoaded)
        {
            var tracks = await Task.Run(() => files.Select(path => _library.Repository.Find(path))
                .OfType<MediaItem>().Where(track => track is { Kind: MediaKind.Music, IsReady: true }).ToList());
            if (IsLoaded) _music.AdoptOpenedTracks(tracks);
        }
    }

    private void OpenMediaFile(string path, MediaItem? item = null)
    {
        if (_closing) return;
        // Gắn khung video trước khi LibVLC bắt đầu tạo đầu ra cho phim.
        var video = MediaFiles.KindOf(path) == MediaKind.Film;
        var resumeAt = 0L;
        if (video)
        {
            if (string.Equals(_playback.CurrentPath, path, StringComparison.OrdinalIgnoreCase))
                SaveVideoProgress(refresh: false);
            try { resumeAt = _library.Repository.ResumePosition(path); }
            catch (SqliteException) { _library.SetStatus("Không thể đọc vị trí xem đã lưu."); }
        }
        if (video && File.Exists(path))
            ShowCinema();

        _playback.Open(path, item?.Title, item?.Artist, resumeAt);
    }

    private void SaveVideoProgress(bool refresh)
    {
        if (_playback is { IsVideo: true, HasStarted: true, CurrentPath: { } path, DurationMs: > 0 })
        {
            try
            {
                _library.Repository.SaveVideoProgress(path, _playback.ElapsedMs, _playback.DurationMs);
                _lastSavedVideo = Stopwatch.GetTimestamp();
            }
            catch (SqliteException)
            {
                _lastSavedVideo = Stopwatch.GetTimestamp();
                if (refresh) _library.SetStatus("Chưa lưu được vị trí xem. MinPlayer sẽ thử lại khi phát.");
            }
        }
        if (refresh) RefreshContinueWatching();
    }

    private void RefreshContinueWatching()
    {
        try
        {
            var films = _library.Repository.ContinueWatching();
            WatchingCards.ItemsSource = films;
            WatchingSection.Visibility = films.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        }
        catch (SqliteException)
        {
            _library.SetStatus("Không thể tải danh sách Tiếp tục xem.");
        }
    }

    private async void AddFolder_Click(object sender, RoutedEventArgs e)
    {
        if (!_library.CanImport) return;
        var dialog = new OpenFolderDialog { Title = "Thêm thư mục phương tiện", Multiselect = true };
        if (dialog.ShowDialog(this) == true)
            await _library.ImportAsync([], dialog.FolderNames);
    }

    private async void Rescan_Click(object sender, RoutedEventArgs e) => await _library.RescanAsync();
    private void CancelScan_Click(object sender, RoutedEventArgs e) => _library.Cancel();

    private async void CheckUpdates_Click(object sender, RoutedEventArgs e)
    {
        if (_updateRequest is not null) return;

        using var request = new CancellationTokenSource();
        _updateRequest = request;
        _availableUpdate = null;
        ReleasePageButton.Visibility = Visibility.Collapsed;
        CheckUpdatesButton.IsEnabled = false;
        SetUpdateStatus("Đang kiểm tra…");
        try
        {
            var result = await ReleaseCheck.Default.CheckAsync(ReleaseCheck.InstalledVersion, request.Token);
            if (request.IsCancellationRequested) return;

            _availableUpdate = result.Page;
            ReleasePageButton.Visibility = _availableUpdate is not null ? Visibility.Visible : Visibility.Collapsed;
            SetUpdateStatus(result.Status switch
            {
                ReleaseCheckStatus.Available => $"Có bản mới {result.Tag}.",
                ReleaseCheckStatus.Current => "Bạn đang dùng phiên bản mới nhất.",
                ReleaseCheckStatus.Unpublished => "GitHub chưa có bản ổn định của MinPlayer.",
                _ => "Không thể kiểm tra cập nhật. Hãy kiểm tra kết nối mạng rồi thử lại."
            });
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        finally
        {
            _updateRequest = null;
            if (!request.IsCancellationRequested) CheckUpdatesButton.IsEnabled = true;
        }
    }

    private void OpenReleasePage_Click(object sender, RoutedEventArgs e)
    {
        if (_availableUpdate is not { } page) return;
        try
        {
            Process.Start(new ProcessStartInfo(page.AbsoluteUri) { UseShellExecute = true });
        }
        catch (System.ComponentModel.Win32Exception)
        {
            SetUpdateStatus("Không thể mở trình duyệt mặc định. Hãy kiểm tra cài đặt trình duyệt của Windows.");
        }
    }

    private void SetUpdateStatus(string message)
    {
        UpdateStatusText.Text = message;
        UIElementAutomationPeer.FromElement(UpdateStatusText)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
        if (ReleasePageButton.IsVisible) ReleasePageButton.BringIntoView();
        else if (UpdateStatusText.IsVisible) UpdateStatusText.BringIntoView();
    }

    private void Window_PreviewDragOver(object sender, DragEventArgs e)
    {
        if (!e.Data.GetDataPresent(DataFormats.FileDrop)) return;
        e.Effects = _library.CanImport ? DragDropEffects.Copy : DragDropEffects.None;
        e.Handled = true;
    }

    private async void Window_Drop(object sender, DragEventArgs e)
    {
        if (!_library.CanImport || e.Data.GetData(DataFormats.FileDrop) is not string[] paths) return;
        e.Handled = true;
        var folders = paths.Where(Directory.Exists).ToArray();
        var files = paths.Where(path => !Directory.Exists(path) && MediaFiles.KindOf(path) is not null).ToArray();
        if (files.Length == 0 && folders.Length == 0)
        {
            _library.SetStatus("Chọn tệp nhạc, phim hoặc thư mục phương tiện để thêm.");
            return;
        }

        await OpenFilesAsync(files, folders);
    }

    private async void LibraryItemRequested(object? sender, MediaItem item)
    {
        if (item is { Kind: MediaKind.Music, IsReady: true })
        {
            var tracks = await _library.MusicSelectionAsync();
            var index = tracks.ToList().FindIndex(track => track.Id == item.Id);
            if (IsLoaded) _music.PlayTracks(index < 0 ? [item] : tracks, Math.Max(index, 0));
        }
        else await ActivateItemAsync(item);
    }

    private async void PlayAllLibraryRequested(object? sender, EventArgs e)
    {
        var tracks = await _library.MusicSelectionAsync();
        if (IsLoaded) _music.PlayTracks(tracks);
    }

    private async void LibraryMusicRequested(object? sender, MusicLibraryRequest request)
    {
        switch (request.Action)
        {
            case MusicLibraryAction.Album: _library.Filter = "Album"; _library.Group = request.Track.Album; break;
            case MusicLibraryAction.Queue: _music.Append(request.Track); break;
            case MusicLibraryAction.Favorite: _music.ToggleFavorite(request.Track); break;
            case MusicLibraryAction.Playlist: await AddTrackToPlaylistAsync(request.Track); break;
        }
    }

    private async Task AddTrackToPlaylistAsync(MediaItem track)
    {
        if (_music.Playlists.Count > 0)
        {
            if (await _dialogs.PlaylistAsync(_music.Playlists) is { } list) _music.AddToPlaylist(track, list);
        }
        else if (await _dialogs.NameAsync("Tạo playlist mới") is { } name)
            _music.RegisterPlaylist(name, [track.Id]);
    }

    private async void PlayMusicTrack(MediaItem track)
    {
        OpenMediaFile(track.Path, track);
        await _library.RecordOpenedAsync(track.Path);
    }

    private async void RecentItem_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { CommandParameter: MediaItem item }) return;
        if (item is { Kind: MediaKind.Music, IsReady: true }) _music.PlayTracks([item]);
        else await ActivateItemAsync(item);
    }

    private async Task ActivateItemAsync(MediaItem item)
    {
        if (item.RequiresAttention)
        {
            if (!_library.CanImport) return;
            var dialog = new OpenFileDialog
            {
                Title = "Định vị lại tệp · " + item.Title,
                Filter = item.Kind == MediaKind.Film ? "Tệp phim|*.mp4;*.mkv;*.webm" : "Tệp nhạc|*.mp3;*.flac;*.wav;*.m4a;*.aac;*.ogg;*.opus"
            };
            if (Directory.Exists(item.Folder))
                dialog.InitialDirectory = item.Folder;
            if (dialog.ShowDialog(this) == true)
            {
                await _library.RelinkAsync(item, dialog.FileName);
                if (IsLoaded)
                {
                    _music.RefreshCatalog();
                    RefreshContinueWatching();
                }
            }
        }
        else if (await _library.CanOpenAsync(item) && IsLoaded)
        {
            OpenMediaFile(item.Path, item);
            await _library.RecordOpenedAsync(item.Path);
        }
    }

    private void ShowCinema()
    {
        if (_cinema is null)
        {
            _cinema = new CinemaWindow(_playback) { Owner = this };
            _cinema.Closed += (_, _) => _cinema = null;
            _cinema.Show();
        }
        else if (_cinema.WindowState == WindowState.Minimized)
        {
            _cinema.WindowState = WindowState.Normal;
        }

        _cinema.Activate();
    }

    private void TransportPlayback(bool? play)
    {
        if (_closing) return;
        if (!_playback.HasMedia)
        {
            if (play != false) _music.PlayRestored();
            return;
        }
        if (_playback.IsVideo && !_playback.IsPlaying && play != false)
            ShowCinema();
        if (play == true) _playback.Resume();
        else if (play == false) _playback.Pause();
        else _playback.TogglePlay();
    }

    private async void Navigate_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button button || button.CommandParameter is not string page)
            return;

        _selectedPage.Tag = null;
        _selectedPage = button;
        _selectedPage.Tag = "Active";
        PageTitle.Text = page;

        HomeView.Visibility = page == "Trang chủ" ? Visibility.Visible : Visibility.Collapsed;
        if (page == "Trang chủ") RefreshContinueWatching();
        NowPlayingView.Visibility = page == "Đang phát" ? Visibility.Visible : Visibility.Collapsed;
        PlaylistView.Visibility = page == "Playlist" ? Visibility.Visible : Visibility.Collapsed;
        if (page == "Playlist") _music.RefreshCollections();
        FolderSettings.Visibility = page == "Cài đặt" ? Visibility.Visible : Visibility.Collapsed;
        var library = page is "Thư viện nhạc" or "Thư viện phim";
        LibraryContent.Visibility = library ? Visibility.Visible : Visibility.Collapsed;
        LibraryCount.Visibility = SearchBox.Visibility = LibraryContent.Visibility;
        HeaderOpen.Visibility = library || page == "Cài đặt" ? Visibility.Collapsed : Visibility.Visible;
        HeaderUrl.Visibility = HeaderOpen.Visibility;
        HeaderFolder.Visibility = library || page == "Trang chủ" ? Visibility.Visible : Visibility.Collapsed;
        if (library)
            HeaderFolder.SetResourceReference(StyleProperty, "AccentButton");
        else
            HeaderFolder.ClearValue(StyleProperty);
        FolderActionLabel.Text = page == "Thư viện phim" ? "Thêm thư mục phim" : "Thêm thư mục";

        if (library)
            await _library.ShowAsync(page == "Thư viện nhạc" ? MediaKind.Music : MediaKind.Film);
    }

    private void Window_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        CompactRail = e.NewSize.Width < 1024;
        RailColumn.Width = new GridLength(CompactRail ? 64 : 240);
    }

    private async void Window_PreviewKeyDown(object sender, KeyEventArgs e)
    {
        if (_dialogs.IsOpen) return;
        if (e.Key == Key.O && Keyboard.Modifiers == ModifierKeys.Control)
        {
            e.Handled = true;
            await PickFileAsync();
        }
        else if (e.Key == Key.L && Keyboard.Modifiers == ModifierKeys.Control)
        {
            e.Handled = true;
            await PickUrlAsync();
        }
        else if (e.Key == Key.F && Keyboard.Modifiers == ModifierKeys.Control && SearchBox.IsVisible)
        {
            e.Handled = true;
            LibrarySearch.Focus();
            LibrarySearch.SelectAll();
        }
        else if (e.Key == Key.Space && Keyboard.Modifiers == ModifierKeys.None &&
                 e.OriginalSource is not (ButtonBase or TextBoxBase or ListBoxItem or ComboBox or ComboBoxItem) && _music.CanTransport)
        {
            e.Handled = true;
            TransportPlayback(null);
        }
        else if (Keyboard.Modifiers == ModifierKeys.Control && e.Key is Key.S or Key.R)
        {
            e.Handled = true;
            if (e.Key == Key.S) _music.ToggleShuffle(); else _music.CycleRepeat();
        }
        else if (Keyboard.Modifiers == ModifierKeys.None && e.Key == Key.F && e.OriginalSource is not TextBoxBase && _music.HasTrack)
        {
            e.Handled = true;
            _music.ToggleFavorite(_music.Current);
        }
        else if (_mediaKeys is null && e.Key is Key.MediaPlayPause or Key.MediaNextTrack or Key.MediaPreviousTrack or Key.MediaStop)
        {
            e.Handled = true;
            if (e.Key == Key.MediaPlayPause) TransportPlayback(null);
            else if (e.Key == Key.MediaStop) TransportPlayback(false);
            else StepPlayback(e.Key == Key.MediaNextTrack ? 1 : -1);
        }
        else if (Keyboard.Modifiers == ModifierKeys.None && _cinema is { } cinema &&
                 (e.Key == Key.F11 || (e.Key == Key.Escape && cinema.IsFullscreen)))
        {
            e.Handled = true;
            cinema.Activate();
            cinema.ToggleFullscreen();
        }
    }

    private void TogglePlay_Click(object sender, RoutedEventArgs e) => TransportPlayback(null);
    private void SeekBack_Click(object sender, RoutedEventArgs e) => StepPlayback(-1);
    private void SeekForward_Click(object sender, RoutedEventArgs e) => StepPlayback(1);
    private void Shuffle_Click(object sender, RoutedEventArgs e) => _music.ToggleShuffle();
    private void Repeat_Click(object sender, RoutedEventArgs e) => _music.CycleRepeat();
    private void Favorite_Click(object sender, RoutedEventArgs e) => _music.ToggleFavorite(_music.Current);
    private void DismissMusicMessage_Click(object sender, RoutedEventArgs e) => _music.SetMessage("");
    private void StepPlayback(int direction)
    {
        if (_playback.IsVideo || _playback.IsStream) _playback.SeekBy(TimeSpan.FromSeconds(direction * 5));
        else _music.Step(direction);
    }
    private void SeekBar_SeekRequested(object? sender, double progress) => _playback.Seek(progress);
    private void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    private void Maximize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    private void Close_Click(object sender, RoutedEventArgs e) => Close();

    protected override async void OnClosing(System.ComponentModel.CancelEventArgs e)
    {
        base.OnClosing(e);
        if (e.Cancel) return;
        if (_closing)
        {
            e.Cancel = true;
            return;
        }
        if (_playback.NeedsAsyncStop)
        {
            e.Cancel = true;
            _closing = true;
            _dialogs.Close();
            await _playback.StopAsync();
            _closing = false;
            Close();
            return;
        }
        _cinema?.Close();
    }

    protected override void OnClosed(EventArgs e)
    {
        _updateRequest?.Cancel();
        _dialogs.Close();
        _mediaKeys?.Dispose();
        _music.Dispose();
        _library.Dispose();
        _playback.Dispose();
        base.OnClosed(e);
    }
}
