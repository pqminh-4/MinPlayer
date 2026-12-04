using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows.Threading;
using Windows.Media;

namespace MinPlayer.App.Music;

internal sealed class MediaKeys : IDisposable
{
    private readonly SystemMediaTransportControls _controls;
    private readonly PlaybackSession _playback;
    private readonly MusicViewModel _music;
    private readonly Dispatcher _dispatcher;
    private readonly Action<bool?> _transport;
    private bool _disposed;

    private MediaKeys(SystemMediaTransportControls controls, PlaybackSession playback, MusicViewModel music, Action<bool?> transport)
    {
        _controls = controls;
        _playback = playback;
        _music = music;
        _transport = transport;
        _dispatcher = Dispatcher.CurrentDispatcher;
        _controls.ButtonPressed += OnButtonPressed;
        _playback.PropertyChanged += OnPlaybackChanged;
        _music.PropertyChanged += OnMusicChanged;
        Update();
    }

    public static MediaKeys? Attach(nint hwnd, PlaybackSession playback, MusicViewModel music, Action<bool?> transport)
    {
        try { return new MediaKeys(SystemMediaTransportControlsInterop.GetForWindow(hwnd), playback, music, transport); }
        catch (Exception error) when (error is COMException or UnauthorizedAccessException or InvalidOperationException) { return null; }
    }

    private void OnButtonPressed(SystemMediaTransportControls sender, SystemMediaTransportControlsButtonPressedEventArgs args)
    {
        var button = args.Button;
        // WinRT có thể gọi trên luồng nền. Chuyển về Dispatcher trước khi chạm vào phiên phát.
        _ = _dispatcher.BeginInvoke(() =>
        {
            if (_disposed) return;
            switch (button)
            {
                case SystemMediaTransportControlsButton.Play: _transport(true); break;
                case SystemMediaTransportControlsButton.Pause: _transport(false); break;
                case SystemMediaTransportControlsButton.Stop: _transport(false); break;
                case SystemMediaTransportControlsButton.Next: if (!_playback.IsVideo) _music.Step(1); break;
                case SystemMediaTransportControlsButton.Previous: if (!_playback.IsVideo) _music.Step(-1); break;
            }
        });
    }

    private void OnPlaybackChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (string.IsNullOrEmpty(e.PropertyName) || e.PropertyName is nameof(PlaybackSession.IsPlaying) or nameof(PlaybackSession.Status)) Update();
    }

    private void OnMusicChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MusicViewModel.Current) or nameof(MusicViewModel.HasQueue)) Update();
    }

    private void Update()
    {
        try
        {
            var available = _playback.HasMedia || _music.HasQueue;
            _controls.IsEnabled = available;
            _controls.IsPlayEnabled = available;
            _controls.IsPauseEnabled = _playback.HasMedia;
            _controls.IsNextEnabled = _controls.IsPreviousEnabled = !_playback.IsVideo && _music.HasQueue;
            _controls.PlaybackStatus = !available ? MediaPlaybackStatus.Closed : _playback.IsPlaying ? MediaPlaybackStatus.Playing : MediaPlaybackStatus.Paused;
            if (!available) return;
            var info = _controls.DisplayUpdater;
            if (_playback.IsVideo)
            {
                info.Type = MediaPlaybackType.Video;
                info.VideoProperties.Title = _playback.Title;
            }
            else
            {
                info.Type = MediaPlaybackType.Music;
                info.MusicProperties.Title = _music.Current?.Title ?? _playback.Title;
                info.MusicProperties.Artist = _music.Current?.Artist ?? "";
                info.MusicProperties.AlbumTitle = _music.Current?.Album ?? "";
            }
            info.Update();
        }
        catch (Exception error) when (error is COMException or UnauthorizedAccessException or InvalidOperationException) { }
    }

    public void Dispose()
    {
        _disposed = true;
        _playback.PropertyChanged -= OnPlaybackChanged;
        _music.PropertyChanged -= OnMusicChanged;
        _controls.ButtonPressed -= OnButtonPressed;
        try { _controls.IsEnabled = false; }
        catch (Exception error) when (error is COMException or UnauthorizedAccessException or InvalidOperationException) { }
    }
}
