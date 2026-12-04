using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Globalization;

namespace MinPlayer.App.Library;

internal enum MusicLibraryAction { Album, Queue, Favorite, Playlist }
internal sealed record MusicLibraryRequest(MusicLibraryAction Action, MediaItem Track);

public partial class LibraryPanel : UserControl
{
    public LibraryPanel() => InitializeComponent();

    internal event EventHandler<MediaItem>? ItemRequested;
    internal event EventHandler<MusicLibraryRequest>? MusicRequested;
    internal event EventHandler? PlayMusicRequested;

    private void Item_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { CommandParameter: MediaItem item })
            ItemRequested?.Invoke(this, item);
    }

    private void Album_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { CommandParameter: MediaItem item }) MusicRequested?.Invoke(this, new(MusicLibraryAction.Album, item));
    }

    private void MusicMenu_Click(object sender, RoutedEventArgs e)
    {
        if (sender is MenuItem { CommandParameter: MediaItem item, Tag: string action } && Enum.TryParse<MusicLibraryAction>(action, out var parsed))
            MusicRequested?.Invoke(this, new(parsed, item));
    }

    private void PlayMusic_Click(object sender, RoutedEventArgs e) => PlayMusicRequested?.Invoke(this, EventArgs.Empty);

    private async void Previous_Click(object sender, RoutedEventArgs e)
    {
        if (DataContext is LibraryViewModel model)
            await model.ChangePageAsync(-1);
    }

    private async void Next_Click(object sender, RoutedEventArgs e)
    {
        if (DataContext is LibraryViewModel model)
            await model.ChangePageAsync(1);
    }
}

public sealed class FilmHeightConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, CultureInfo culture) =>
        value is double width && width > 0 ? width * 9 / 16 : 178d;

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture) => Binding.DoNothing;
}
