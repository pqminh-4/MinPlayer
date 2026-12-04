using System.IO;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;
using MinPlayer.App.Library;

namespace MinPlayer.App.Music;

public partial class PlaylistPanel : UserControl
{
    public PlaylistPanel() => InitializeComponent();

    private MusicViewModel? Model => DataContext as MusicViewModel;
    internal LibraryViewModel? Library { get; set; }
    internal MusicDialogs? Dialogs { get; set; }
    internal event EventHandler? BrowseLibraryRequested;

    private void Tab_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string tab } selected) return;
        ListsView.Visibility = tab == "Lists" ? Visibility.Visible : Visibility.Collapsed;
        FavoritesView.Visibility = tab == "Favorites" ? Visibility.Visible : Visibility.Collapsed;
        HistoryView.Visibility = tab == "History" ? Visibility.Visible : Visibility.Collapsed;
        foreach (var button in new[] { ListsTab, FavoritesTab, HistoryTab }) button.ClearValue(StyleProperty);
        selected.SetResourceReference(StyleProperty, "AccentButton");
    }

    private async void Create_Click(object sender, RoutedEventArgs e)
    {
        if (Model is { } model && Dialogs is { } dialogs && await dialogs.NameAsync("Tạo playlist mới") is { } name)
            model.RegisterPlaylist(name);
    }

    private async void Rename_Click(object sender, RoutedEventArgs e)
    {
        if (Model is { SelectedPlaylist: { } list } model && Dialogs is { } dialogs &&
            await dialogs.NameAsync("Đổi tên playlist", list.Name) is { } name) model.RenamePlaylist(name);
    }

    private void Delete_Click(object sender, RoutedEventArgs e)
    {
        if (Model is { SelectedPlaylist: { } list } model && Window.GetWindow(this) is { } owner &&
            MessageBox.Show(owner, $"Xóa playlist “{list.Name}”?", "Xóa playlist", MessageBoxButton.YesNo, MessageBoxImage.Question) == MessageBoxResult.Yes)
            model.DeletePlaylist();
    }

    private void AddFromLibrary_Click(object sender, RoutedEventArgs e) => BrowseLibraryRequested?.Invoke(this, EventArgs.Empty);
    private void PlayAll_Click(object sender, RoutedEventArgs e) => Model?.PlayFromPlaylist();

    private void Remove_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: PlaylistTrack track }) Model?.RemoveFromPlaylist(track);
    }

    private void PlaylistSong_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: PlaylistTrack track }) Model?.PlayFromPlaylist(track);
    }

    private void FavoriteSong_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: MediaItem track } && Model is { } model)
            model.PlayTracks(model.Favorites, model.Favorites.ToList().FindIndex(item => item.Id == track.Id));
    }

    private void Unfavorite_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: MediaItem track }) Model?.ToggleFavorite(track);
    }

    private void HistorySong_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: MusicHistory item }) Model?.PlayTracks([item.Track]);
    }

    private async void Import_Click(object sender, RoutedEventArgs e)
    {
        if (Model is not { } model || Library is not { } library || Window.GetWindow(this) is not { } owner) return;
        if (!library.CanImport) { model.SetMessage("Hãy đợi lượt quét hiện tại hoàn tất."); return; }
        var dialog = new OpenFileDialog { Title = "Nhập playlist M3U8", Filter = "Playlist M3U8|*.m3u8" };
        if (dialog.ShowDialog(owner) != true) return;
        try
        {
            var result = await Task.Run(() => PlaylistFiles.Import(dialog.FileName));
            if (result.Paths.Count == 0) { model.SetMessage("Playlist không chứa tệp nhạc cục bộ đọc được."); return; }
            if (!library.CanImport) { model.SetMessage("Hãy đợi lượt quét hiện tại hoàn tất."); return; }
            if (!await library.ImportAsync(result.Paths, [])) return;
            var tracks = await Task.Run(() => result.Paths.Select(path => library.Repository.Find(path))
                .Where(track => track is { IsReady: true }).Select(track => track!.Id).ToList());
            if (tracks.Count == 0) { model.SetMessage("Playlist không chứa tệp nhạc cục bộ đọc được."); return; }
            model.RegisterPlaylist(Path.GetFileNameWithoutExtension(dialog.FileName), tracks);
            var skipped = result.Skipped + result.Paths.Count - tracks.Count;
            model.SetMessage(skipped == 0 ? $"Đã nhập {tracks.Count} bài hát." : $"Đã nhập {tracks.Count} bài hát, bỏ qua {skipped} mục.");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or ArgumentException or Microsoft.Data.Sqlite.SqliteException)
        { model.SetMessage("Không thể nhập playlist đã chọn."); }
    }

    private async void Export_Click(object sender, RoutedEventArgs e)
    {
        if (Model is not { SelectedPlaylist: { } list } model || Window.GetWindow(this) is not { } owner) return;
        var filename = string.Concat(list.Name.Select(character => Path.GetInvalidFileNameChars().Contains(character) ? '_' : character));
        var dialog = new SaveFileDialog { Title = "Xuất playlist M3U8", Filter = "Playlist M3U8|*.m3u8", FileName = filename,
            DefaultExt = ".m3u8", AddExtension = true };
        if (dialog.ShowDialog(owner) != true) return;
        try
        {
            var items = model.PlaylistTracks.Select(track => track.Track).ToArray();
            await Task.Run(() => PlaylistFiles.Export(dialog.FileName, items));
            model.SetMessage("Đã lưu playlist M3U8.");
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or ArgumentException)
        { model.SetMessage("Không thể xuất playlist tới vị trí đã chọn."); }
    }
}
