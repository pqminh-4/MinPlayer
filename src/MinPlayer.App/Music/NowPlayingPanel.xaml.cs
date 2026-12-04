using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using Microsoft.Win32;
using MinPlayer.App.Library;

namespace MinPlayer.App.Music;

public partial class NowPlayingPanel : UserControl
{
    private const string QueueDragFormat = "MinPlayer.QueueSlot";
    private Point _dragOrigin;
    private QueueRow? _dragRow;

    public NowPlayingPanel() => InitializeComponent();

    private MusicViewModel? Model => DataContext as MusicViewModel;
    internal event EventHandler<MediaItem>? AddPlaylistRequested;
    internal event EventHandler? CinemaRequested;

    private void Favorite_Click(object sender, RoutedEventArgs e) => Model?.ToggleFavorite(Model.Current);

    private void AddPlaylist_Click(object sender, RoutedEventArgs e)
    {
        if (Model?.Current is { } item) AddPlaylistRequested?.Invoke(this, item);
    }

    private void Cinema_Click(object sender, RoutedEventArgs e) => CinemaRequested?.Invoke(this, EventArgs.Empty);

    private async void OpenLyrics_Click(object sender, RoutedEventArgs e)
    {
        if (Model is not { } model) return;
        var dialog = new OpenFileDialog { Title = "Mở lời bài hát", Filter = "Lời bài hát LRC|*.lrc" };
        if (dialog.ShowDialog(Window.GetWindow(this)) == true) await model.LoadLyricsAsync(dialog.FileName);
    }

    private void LyricSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (LyricList.SelectedItem is { } active) LyricList.ScrollIntoView(active);
    }

    private void QueueUp_Click(object sender, RoutedEventArgs e) => MoveRow(sender, -1);
    private void QueueDown_Click(object sender, RoutedEventArgs e) => MoveRow(sender, 1);

    private void MoveRow(object sender, int delta)
    {
        if (sender is FrameworkElement { DataContext: QueueRow row } && Model is { } model)
            model.Move(row, QueueList.Items.IndexOf(row) + delta);
    }

    private void QueueRemove_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: QueueRow row }) Model?.Remove(row);
    }

    private void QueuePlay_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: QueueRow row }) Model?.PlayQueueRow(row);
    }

    private void Grip_Down(object sender, MouseButtonEventArgs e)
    {
        _dragOrigin = e.GetPosition(QueueList);
        _dragRow = (sender as FrameworkElement)?.DataContext as QueueRow;
    }

    private void Grip_Move(object sender, MouseEventArgs e)
    {
        if (e.LeftButton != MouseButtonState.Pressed) { _dragRow = null; return; }
        if (_dragRow is not { } row) return;
        var position = e.GetPosition(QueueList);
        if (Math.Abs(position.X - _dragOrigin.X) < SystemParameters.MinimumHorizontalDragDistance &&
            Math.Abs(position.Y - _dragOrigin.Y) < SystemParameters.MinimumVerticalDragDistance) return;
        _dragRow = null;
        DragDrop.DoDragDrop((DependencyObject)sender, new DataObject(QueueDragFormat, row.Slot), DragDropEffects.Move);
    }

    private void Queue_DragOver(object sender, DragEventArgs e)
    {
        if (!e.Data.GetDataPresent(QueueDragFormat)) return;
        e.Effects = DragDropEffects.Move;
        e.Handled = true;
    }

    private void Queue_Drop(object sender, DragEventArgs e)
    {
        if (Model is not { } model || e.Data.GetData(QueueDragFormat) is not string slot ||
            model.Queue.FirstOrDefault(item => item.Slot == slot) is not { } row) return;
        var container = ItemsControl.ContainerFromElement(QueueList, e.OriginalSource as DependencyObject);
        var target = container is null ? model.Queue.Count - 1 : QueueList.ItemContainerGenerator.IndexFromContainer(container);
        model.Move(row, target);
        e.Handled = true;
    }

    private void Sleep_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string time } && int.TryParse(time, out var minutes)) Model?.SetSleep(minutes);
    }
}
