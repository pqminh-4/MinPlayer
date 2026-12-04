using System.ComponentModel;
using System.IO;
using System.Runtime.CompilerServices;
using System.Windows.Threading;
using Microsoft.Data.Sqlite;

namespace MinPlayer.App.Library;

internal sealed record LibraryFilter(string Key, string Label)
{
    public override string ToString() => Label;
}
internal sealed record SortChoice(LibrarySort Value, string Label)
{
    public override string ToString() => Label;
}

internal sealed class LibraryViewModel : INotifyPropertyChanged, IDisposable
{
    private const int PageSize = 48;
    private static readonly LibraryFilter[] MusicFilters =
        [new("All", "Tất cả"), new("Album", "Album"), new("Artist", "Nghệ sĩ"), new("Folder", "Thư mục"), new("Issues", "Tệp lỗi")];
    private static readonly LibraryFilter[] FilmFilters =
        [new("All", "Tất cả"), new("4K", "4K"), new("MKV", "MKV"), new("MP4", "MP4"), new("WEBM", "WebM"), new("Issues", "Tệp lỗi")];

    private readonly LibraryRepository _repository;
    private readonly LibraryScanner _scanner;
    private readonly DispatcherTimer _searchDebounce;
    private CancellationTokenSource? _operation;
    private int _refreshVersion;
    private int _page;
    private bool _disposed;
    private MediaKind _kind;
    private string _search = "";
    private string _filter = "All";
    private string? _group;
    private LibrarySort _sort;
    private int _total;
    private int _readyMusicCount;
    private IReadOnlyList<MediaItem> _items = [];
    private IReadOnlyList<MediaItem> _highlights = [];
    private IReadOnlyList<MediaItem> _recent = [];
    private IReadOnlyList<LibraryRoot> _roots = [];
    private IReadOnlyList<string> _groupChoices = [];
    private string _status = "";
    private double _progress;
    private bool _progressIndeterminate;

    public LibraryViewModel(string directory)
    {
        _repository = new LibraryRepository(directory);
        _scanner = new LibraryScanner(_repository);
        _searchDebounce = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(105) };
        _searchDebounce.Tick += SearchDebounce_Tick;
    }

    public event PropertyChangedEventHandler? PropertyChanged;
    internal LibraryRepository Repository => _repository;

    internal Task<IReadOnlyList<MediaItem>> MusicSelectionAsync(string? album = null, bool allReady = false)
    {
        var query = allReady ? new LibraryQuery(MediaKind.Music, "", "Ready", LibrarySort.Title, Limit: -1)
            : album is null ? new LibraryQuery(MediaKind.Music, _search, _filter, _sort, Limit: -1, GroupValue: _group)
            : new LibraryQuery(MediaKind.Music, "", "Album", LibrarySort.Title, Limit: -1, GroupValue: album);
        return Task.Run<IReadOnlyList<MediaItem>>(() => _repository.Search(query).Items);
    }

    internal async Task<MediaItem?> ResolveAsync(string path) => await Task.Run(() => _repository.Find(path));

    public IReadOnlyList<SortChoice> SortOptions { get; } =
        [new(LibrarySort.Title, "Tiêu đề"), new(LibrarySort.Newest, "Mới sửa đổi"), new(LibrarySort.Duration, "Thời lượng")];

    public bool IsMusic => _kind == MediaKind.Music;
    public bool IsFilm => !IsMusic;
    public IReadOnlyList<LibraryFilter> Filters => IsMusic ? MusicFilters : FilmFilters;
    public IReadOnlyList<MediaItem> Items => _items;
    public IReadOnlyList<MediaItem> Highlights => _highlights;
    public IReadOnlyList<MediaItem> Recent => _recent;
    public IReadOnlyList<LibraryRoot> Roots => _roots;
    public IReadOnlyList<string> Groups => _groupChoices;
    public bool HasGroups => _groupChoices.Count > 0;
    public bool HasItems => _items.Count > 0;
    public bool HasHighlights => _highlights.Count > 0;
    public bool HasRecent => _recent.Count > 0;
    public bool HasReadyMusic => _readyMusicCount > 0;
    public string ReadyMusicLabel => $"{_readyMusicCount:N0} bài sẵn sàng";
    public bool HasRoots => _roots.Count > 0;
    public string Status => _status;
    public bool HasStatus => _status.Length > 0;
    public double Progress => _progress;
    public bool ProgressIndeterminate => _progressIndeterminate;
    public bool IsBusy => _operation is not null;
    public bool CanImport => !IsBusy;
    public bool CanScan => HasRoots && CanImport;
    public string ItemCount => $"{_total:N0} tệp cục bộ";
    public string EmptyText => _search.Trim().Length == 0 && _filter == "All" ?
        IsMusic ? "Chưa có tệp nhạc. Mở tệp hoặc chọn Thêm thư mục để bắt đầu." : "Chưa có tệp phim. Mở tệp hoặc chọn Thêm thư mục phim để bắt đầu."
        : "Không tìm thấy tệp phù hợp.";
    public bool HasPrevious => _page > 0;
    public bool HasNext => (_page + 1) * PageSize < _total;
    public bool HasPages => HasPrevious || HasNext;
    public string PageLabel => $"Trang {_page + 1:N0} / {Math.Max(1, (_total + PageSize - 1) / PageSize):N0}";

    public string Search
    {
        get => _search;
        set
        {
            if (value == _search) return;
            _search = value;
            Changed();
            ScheduleRefresh();
        }
    }

    public string Filter
    {
        get => _filter;
        set
        {
            if (string.IsNullOrEmpty(value) || value == _filter) return;
            _filter = value;
            _group = null;
            Changed();
            Changed(nameof(Group));
            ScheduleRefresh();
        }
    }

    public string? Group
    {
        get => _group;
        set
        {
            if (value == _group) return;
            _group = value;
            Changed();
            ScheduleRefresh();
        }
    }

    public LibrarySort Sort
    {
        get => _sort;
        set
        {
            if (value == _sort) return;
            _sort = value;
            Changed();
            ScheduleRefresh();
        }
    }

    public Task ShowAsync(MediaKind kind)
    {
        if (kind != _kind)
        {
            _kind = kind;
            _filter = "All";
            _group = null;
            _search = "";
            _items = [];
            _highlights = [];
            Changed(nameof(IsMusic));
            Changed(nameof(IsFilm));
            Changed(nameof(Filters));
            Changed(nameof(Filter));
            Changed(nameof(Search));
            Changed(nameof(Group));
            Changed(nameof(Items));
            Changed(nameof(Highlights));
            Changed(nameof(HasItems));
            Changed(nameof(HasHighlights));
        }
        _page = 0;
        return RefreshAsync();
    }

    public Task ChangePageAsync(int delta)
    {
        if ((delta < 0 && !HasPrevious) || (delta > 0 && !HasNext))
            return Task.CompletedTask;
        _page += delta;
        return RefreshAsync();
    }

    public async Task<bool> ImportAsync(IReadOnlyList<string> files, IReadOnlyList<string> folders, string? openedPath = null)
    {
        if (IsBusy || _disposed) return false;
        var completed = false;
        using var operation = BeginOperation();
        var progress = new Progress<ScanStatus>(state =>
        {
            if (_operation != operation) return;
            _progressIndeterminate = state.Total == 0;
            _progress = state.Total > 0 ? 100d * state.Visited / state.Total : 0;
            Changed(nameof(Progress));
            Changed(nameof(ProgressIndeterminate));
            SetStatus(state.Label);
        });

        try
        {
            var result = await Task.Run(() => _scanner.ScanAsync(files, folders, progress, operation.Token));
            completed = true;
            SetStatus(result.Issues == 0 ? $"Đã kiểm tra {result.Visited:N0} tệp." :
                $"Đã kiểm tra {result.Visited:N0} tệp. {result.Issues:N0} tệp hoặc thư mục cần kiểm tra.");
        }
        catch (OperationCanceledException)
        {
            SetStatus("Đã hủy quét. Các lô đã lưu vẫn có trong thư viện.");
        }
        catch (Exception error) when (IsLibraryError(error))
        {
            SetStatus("Không thể hoàn tất quét thư viện. Hãy kiểm tra thư mục rồi thử lại.");
        }
        finally
        {
            EndOperation();
        }

        if (openedPath is not null)
            await RecordOpenedAsync(openedPath);
        else
            await RefreshAsync();
        return completed;
    }

    public Task RescanAsync() => ImportAsync([], Roots.Select(root => root.Path).ToList());

    public async Task CheckOfflineRootsAsync()
    {
        if (_disposed || IsBusy || !HasRoots) return;
        var roots = Roots;
        try
        {
            var changed = await Task.Run(() =>
            {
                var offline = roots.Where(root => !root.IsMissing && LibraryScanner.RootIsMissing(root.Path)).ToList();
                foreach (var root in offline)
                    _repository.FinishRoot(root.Path, true, _repository.ItemsUnder(root.Path).Values.Select(item => item.Id));
                return offline.Count > 0;
            });
            if (changed)
                await RefreshAsync();
        }
        catch (Exception error) when (IsLibraryError(error)) { SetStatus("Không thể xác minh các thư mục đã thêm."); }
    }

    public async Task RelinkAsync(MediaItem item, string path)
    {
        if (IsBusy || _disposed) return;
        using var operation = BeginOperation();
        SetStatus("Đang kiểm tra vị trí mới…");
        try
        {
            var linked = await Task.Run(() => _scanner.RelinkAsync(item, path, operation.Token));
            SetStatus(linked is null ? "Không thể dùng tệp đã chọn. Hãy chọn một tệp cùng loại đọc được." : "Đã cập nhật vị trí tệp.");
        }
        catch (OperationCanceledException) { SetStatus("Đã hủy định vị lại."); }
        catch (Exception error) when (IsLibraryError(error)) { SetStatus("Không thể cập nhật vị trí tệp."); }
        finally { EndOperation(); }
        await RefreshAsync();
    }

    public async Task<bool> CanOpenAsync(MediaItem item)
    {
        if (_disposed || !item.IsReady) return false;
        try
        {
            var available = await Task.Run(() =>
            {
                try { return !File.GetAttributes(item.Path).HasFlag(FileAttributes.Directory); }
                catch (Exception error) when (error is FileNotFoundException or DirectoryNotFoundException or DriveNotFoundException)
                {
                    _repository.MarkMissing(item.Id);
                    return false;
                }
            });
            if (available)
                return true;
            SetStatus("Không tìm thấy tệp. Chọn Định vị lại để cập nhật đường dẫn.");
            await RefreshAsync();
        }
        catch (Exception error) when (IsLibraryError(error)) { SetStatus("Không thể truy cập tệp đã chọn."); }
        return false;
    }

    public async Task RecordOpenedAsync(string path)
    {
        if (_disposed) return;
        try
        {
            await Task.Run(() =>
            {
                if (_repository.Find(path) is { IsReady: true } item)
                    _repository.MarkOpened(item.Id);
            });
            await RefreshAsync();
        }
        catch (Exception error) when (IsLibraryError(error)) { SetStatus("Không thể lưu tệp mở gần đây."); }
    }

    public async Task RefreshAsync()
    {
        if (_disposed) return;
        var version = ++_refreshVersion;
        var page = _page;
        var query = new LibraryQuery(_kind, _search, _filter, _sort, page * PageSize, PageSize, _group);
        try
        {
            var state = await Task.Run(() =>
            {
                var results = _repository.Search(query);
                var groups = _repository.Groups(query.Kind, query.Filter);
                var readyMusic = _repository.Search(new LibraryQuery(MediaKind.Music, "", "Ready", LibrarySort.Title, Limit: 0)).Total;
                return (results, groups, readyMusic, recent: _repository.Recent(), roots: _repository.Roots());
            });
            if (_disposed || version != _refreshVersion) return;
            if (state.results.Items.Count == 0 && page > 0)
            {
                _page = Math.Max(0, (state.results.Total - 1) / PageSize);
                await RefreshAsync();
                return;
            }

            _items = state.results.Items;
            _total = state.results.Total;
            var groupsChanged = !_groupChoices.SequenceEqual(state.groups);
            if (groupsChanged)
            {
                _groupChoices = state.groups;
                Changed(nameof(Groups));
            }
            _recent = state.recent;
            _readyMusicCount = state.readyMusic;
            _roots = state.roots;
            _highlights = IsMusic ? _items.Where(item => item.IsReady && item.Album.Length > 0)
                .DistinctBy(item => (item.Album, item.Artist)).Take(5).ToList() : [];
            foreach (var property in new[] { nameof(Items), nameof(ItemCount), nameof(HasGroups), nameof(Recent),
                nameof(HasRecent), nameof(HasReadyMusic), nameof(ReadyMusicLabel), nameof(Roots), nameof(HasRoots), nameof(CanScan), nameof(HasItems), nameof(EmptyText),
                nameof(HasPrevious), nameof(HasNext), nameof(HasPages), nameof(PageLabel), nameof(Highlights), nameof(HasHighlights) })
                Changed(property);
        }
        catch (Exception error) when (IsLibraryError(error))
        {
            if (!_disposed && version == _refreshVersion)
                SetStatus("Không thể đọc thư viện. Hãy thử lại.");
        }
    }

    public void Cancel() => _operation?.Cancel();

    private CancellationTokenSource BeginOperation()
    {
        _operation = new CancellationTokenSource();
        _progress = 0;
        _progressIndeterminate = true;
        Changed(nameof(Progress));
        Changed(nameof(ProgressIndeterminate));
        SetStatus("Đang chuẩn bị quét…");
        NotifyOperation();
        return _operation;
    }

    private void EndOperation()
    {
        _operation = null;
        NotifyOperation();
    }

    private void NotifyOperation()
    {
        Changed(nameof(IsBusy));
        Changed(nameof(CanImport));
        Changed(nameof(CanScan));
    }

    public void SetStatus(string text)
    {
        _status = text;
        Changed(nameof(Status));
        Changed(nameof(HasStatus));
    }

    private void ScheduleRefresh()
    {
        ++_refreshVersion;
        _page = 0;
        _searchDebounce.Stop();
        _searchDebounce.Start();
    }

    private async void SearchDebounce_Tick(object? sender, EventArgs e)
    {
        _searchDebounce.Stop();
        await RefreshAsync();
    }

    private static bool IsLibraryError(Exception exception) => exception is IOException or UnauthorizedAccessException or SqliteException or ArgumentException;
    private void Changed([CallerMemberName] string? property = null) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(property));

    public void Dispose()
    {
        _disposed = true;
        _searchDebounce.Stop();
        _searchDebounce.Tick -= SearchDebounce_Tick;
        Cancel();
    }
}
