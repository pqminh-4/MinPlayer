using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Automation;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Shell;
using System.Windows.Threading;
using LibVLCSharp.Shared;
using Microsoft.Win32;

namespace MinPlayer.App;

public partial class CinemaWindow : Window
{
    private const uint NearestMonitor = 2;
    private const uint KeepZOrder = 0x0004;
    private const uint KeepActivation = 0x0010;

    private readonly PlaybackSession _playback;
    private readonly DispatcherTimer _optionsTimer;
    private bool _fullscreen;
    private bool _floating;
    private Button? _optionsAnchor;
    private ChoiceKind _choiceKind;
    private bool _closing;
    private bool _closed;
    private NativeRect _windowedBounds;
    private WindowState _windowedState;
    private NativeRect _floatingReturnBounds;
    private WindowState _floatingReturnState;
    private enum ChoiceKind { Aspect, Chapter, Audio, Subtitle }
    private sealed record Option(int Id, string Label)
    {
        public override string ToString() => Label;
    }
    private static readonly string?[] AspectRatios = [null, "16:9", "4:3", "21:9", "1:1"];

    internal CinemaWindow(PlaybackSession playback)
    {
        InitializeComponent();
        _playback = playback;
        DataContext = playback;
        VideoSurface.MediaPlayer = playback.Player;
        playback.Player.EnableKeyInput = false;
        playback.Player.EnableMouseInput = false;
        _optionsTimer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(350) };
        _optionsTimer.Tick += (_, _) => RefreshOptions();
        playback.TrackChanged += OnTrackChanged;
        OnTrackChanged(null, EventArgs.Empty);
    }

    private void OnKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Handled || Keyboard.Modifiers != ModifierKeys.None)
            return;

        var interactive = Keyboard.FocusedElement is ButtonBase or TextBoxBase or Slider or ComboBox or ComboBoxItem;
        switch (e.Key)
        {
            case Key.Escape when SelectionMenu.IsVisible:
                CloseOptions(restoreFocus: true);
                break;
            case Key.F11:
                ToggleFullscreen();
                break;
            case Key.Escape when _fullscreen:
                ToggleFullscreen();
                break;
            case Key.Escape when _floating:
                ToggleFloating();
                break;
            case Key.Escape when AdvancedPanel.IsVisible:
                ShowAdvanced(false);
                AdvancedButton.Focus();
                break;
            case Key.Space when !interactive:
                _playback.TogglePlay();
                break;
            case Key.Left when !interactive:
                _playback.SeekBy(TimeSpan.FromSeconds(-5));
                break;
            case Key.Right when !interactive:
                _playback.SeekBy(TimeSpan.FromSeconds(5));
                break;
            default:
                return;
        }

        e.Handled = true;
    }

    internal bool IsFullscreen => _fullscreen;

    internal void ToggleFullscreen()
    {
        if (_floating)
            ToggleFloating();
        var handle = new WindowInteropHelper(this).Handle;
        var chrome = WindowChrome.GetWindowChrome(this);
        if (_fullscreen)
        {
            _fullscreen = false;
            Topmost = false;
            ResizeMode = ResizeMode.CanResize;
            chrome.CaptionHeight = 58;
            chrome.ResizeBorderThickness = new Thickness(6);
            TitleStrip.Visibility = Visibility.Visible;
            FullscreenLabel.Text = "Toàn màn hình";
            AutomationProperties.SetName(FullscreenButton, FullscreenLabel.Text);
            SetBounds(handle, _windowedBounds);
            WindowState = _windowedState;
            return;
        }

        // Dùng tọa độ vật lý của màn hình hiện tại để giữ đúng vị trí khi tỷ lệ DPI khác nhau.
        var monitor = MonitorFromWindow(handle, NearestMonitor);
        var bounds = new NativeMonitorInfo { Size = Marshal.SizeOf<NativeMonitorInfo>() };
        if (!GetMonitorInfo(monitor, ref bounds) || !GetWindowRect(handle, out _windowedBounds))
            return;

        _fullscreen = true;
        _windowedState = WindowState;
        WindowState = WindowState.Normal;
        ResizeMode = ResizeMode.NoResize;
        chrome.CaptionHeight = 0;
        chrome.ResizeBorderThickness = new Thickness(0);
        TitleStrip.Visibility = Visibility.Collapsed;
        FullscreenLabel.Text = "Thoát toàn màn hình";
        AutomationProperties.SetName(FullscreenButton, FullscreenLabel.Text);
        Topmost = true;
        SetBounds(handle, bounds.Monitor);
    }

    internal bool IsFloating => _floating;

    internal void ToggleFloating()
    {
        if (_fullscreen)
            ToggleFullscreen();
        var handle = new WindowInteropHelper(this).Handle;
        if (_floating)
        {
            _floating = false;
            Topmost = false;
            ResizeMode = ResizeMode.CanResize;
            MinWidth = 620;
            MinHeight = 340;
            SetBounds(handle, _floatingReturnBounds);
            WindowState = _floatingReturnState;
        }
        else
        {
            var monitor = MonitorFromWindow(handle, NearestMonitor);
            var bounds = new NativeMonitorInfo { Size = Marshal.SizeOf<NativeMonitorInfo>() };
            if (!GetMonitorInfo(monitor, ref bounds) || !GetWindowRect(handle, out _floatingReturnBounds))
                return;

            // Neo cửa sổ vào vùng làm việc và giữ nguyên VideoView khi đổi chế độ.
            _floating = true;
            _floatingReturnState = WindowState;
            WindowState = WindowState.Normal;
            MinWidth = 360;
            MinHeight = 240;
            ResizeMode = ResizeMode.NoResize;
            Topmost = true;
            var dpiScale = Math.Max(96, GetDpiForWindow(handle)) / 96.0;
            var work = bounds.WorkArea;
            var right = work.Right - (int)(20 * dpiScale);
            var bottom = work.Bottom - (int)(20 * dpiScale);
            SetBounds(handle, new NativeRect
            {
                Left = Math.Max(work.Left, right - (int)(480 * dpiScale)),
                Top = Math.Max(work.Top, bottom - (int)(330 * dpiScale)),
                Right = right, Bottom = bottom
            });
            ShowAdvanced(false);
        }
        var fullControls = _floating ? Visibility.Collapsed : Visibility.Visible;
        SubtitlesButton.Visibility = AdvancedButton.Visibility = FullscreenButton.Visibility = RestartButton.Visibility = fullControls;
        BackButton.Visibility = fullControls;
        TransportSurface.Margin = _floating ? new Thickness(10, 0, 10, 8) : new Thickness(24, 0, 24, 20);
        CinemaVolume.Width = _floating ? 74 : 96;
        FloatingLabel.Text = _floating ? "Thoát cửa sổ nổi" : "Cửa sổ nổi";
        AutomationProperties.SetName(FloatingAction, FloatingLabel.Text);
        FloatingAction.Focus();
    }

    private void OnTrackChanged(object? sender, EventArgs e)
    {
        ShowAdvanced(false);
        AspectPicker.Content = "Tự động";
        DefaultRate.IsChecked = true;
        SubtitleDelay.Text = "0 ms";
        OptionMessage.Visibility = Visibility.Collapsed;
    }

    private void ShowAdvanced(bool show)
    {
        AdvancedPanel.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        AdvancedButton.Tag = show ? "Active" : null;
        if (show)
        {
            RefreshOptions();
            _optionsTimer.Start();
        }
        else
        {
            _optionsTimer.Stop();
            CloseOptions(restoreFocus: false);
        }
    }

    private void RefreshOptions()
    {
        if (!_playback.CanControlVideo) return;
        UpdatePicker(AspectPicker, ChoiceKind.Aspect);
        UpdatePicker(ChapterPicker, ChoiceKind.Chapter);
        UpdatePicker(AudioPicker, ChoiceKind.Audio);
        UpdatePicker(SubtitlePicker, ChoiceKind.Subtitle);
        SubtitleDelay.Text = $"{_playback.Player.SpuDelay / 1000:+0;-0;0} ms";
    }

    private (Option[] Options, int Current) ReadChoices(ChoiceKind kind)
    {
        var player = _playback.Player;
        return kind switch
        {
            ChoiceKind.Aspect => (AspectRatios.Select((ratio, index) => new Option(index, ratio ?? "Tự động")).ToArray(),
                Math.Max(0, Array.IndexOf(AspectRatios, player.AspectRatio))),
            ChoiceKind.Chapter => (player.FullChapterDescriptions(-1).Select((chapter, index) =>
                new Option(index, string.IsNullOrWhiteSpace(chapter.Name) ? $"Chapter {index + 1}" : chapter.Name.Trim())).ToArray(), player.Chapter),
            ChoiceKind.Audio => (player.AudioTrackDescription.Where(track => track.Id >= 0)
                .Select(track => new Option(track.Id, string.IsNullOrWhiteSpace(track.Name) ? $"Track {track.Id}" : track.Name.Trim())).ToArray(), player.AudioTrack),
            _ => ([new Option(-1, "Tắt"), .. player.SpuDescription.Where(track => track.Id >= 0)
                .Select(track => new Option(track.Id, string.IsNullOrWhiteSpace(track.Name) ? $"Phụ đề {track.Id}" : track.Name.Trim()))], player.Spu)
        };
    }

    private void UpdatePicker(Button picker, ChoiceKind kind)
    {
        var (choices, current) = ReadChoices(kind);
        picker.IsEnabled = choices.Length > 0;
        picker.Content = choices.FirstOrDefault(choice => choice.Id == current)?.Label ?? "—";
    }

    private void OpenOptions_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string value } button && Enum.TryParse<ChoiceKind>(value, out var kind))
            OpenOptions(button, kind);
    }

    private void OpenOptions(Button anchor, ChoiceKind kind)
    {
        if (!_playback.CanControlVideo) return;
        if (_optionsAnchor == anchor)
        {
            CloseOptions(restoreFocus: true);
            return;
        }

        var (options, current) = ReadChoices(kind);
        _optionsAnchor = anchor;
        _choiceKind = kind;
        SelectionHeading.Text = AutomationProperties.GetName(anchor);
        SelectionItems.ItemsSource = options;
        SelectionMenu.Visibility = Visibility.Visible;
        SelectionItems.UpdateLayout();
        var index = Math.Max(0, Array.FindIndex(options, option => option.Id == current));
        if (SelectionItems.ItemContainerGenerator.ContainerFromIndex(index) is ContentPresenter item &&
            item.ContentTemplate?.FindName("ChoiceButton", item) is Button button)
            button.Focus();
    }

    private void CloseOptions(bool restoreFocus)
    {
        if (SelectionMenu.Visibility != Visibility.Visible) return;
        SelectionMenu.Visibility = Visibility.Collapsed;
        SelectionItems.ItemsSource = null;
        if (restoreFocus) _optionsAnchor?.Focus();
        _optionsAnchor = null;
    }

    private void CloseOptions_Click(object sender, RoutedEventArgs e) => CloseOptions(restoreFocus: true);

    private void SelectOption_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { DataContext: Option option }) return;
        CloseOptions(restoreFocus: true);
        if (!_playback.CanControlVideo) return;
        var player = _playback.Player;
        switch (_choiceKind)
        {
            case ChoiceKind.Aspect: player.AspectRatio = AspectRatios[option.Id]; break;
            case ChoiceKind.Chapter: player.Chapter = option.Id; break;
            case ChoiceKind.Audio:
                if (!player.SetAudioTrack(option.Id)) ShowOptionMessage("Không thể chuyển track âm thanh.");
                break;
            case ChoiceKind.Subtitle:
                if (!player.SetSpu(option.Id)) ShowOptionMessage("Không thể chuyển phụ đề.");
                break;
        }
        RefreshOptions();
    }

    private void Rate_Click(object sender, RoutedEventArgs e)
    {
        if (_playback.CanControlVideo && sender is RadioButton { Tag: string rate } &&
            _playback.Player.SetRate(float.Parse(rate, CultureInfo.InvariantCulture)) != 0)
        {
            ShowOptionMessage("Nguồn này không hỗ trợ tốc độ đã chọn.");
            DefaultRate.IsChecked = true;
        }
    }

    internal bool AddSubtitle(string path) => _playback.CanControlVideo && File.Exists(path) &&
        _playback.Player.AddSlave(MediaSlaveType.Subtitle, new Uri(path).AbsoluteUri, true);

    private void OpenSubtitle_Click(object sender, RoutedEventArgs e)
    {
        var dialog = new OpenFileDialog { Title = "Mở phụ đề rời", Filter = "Phụ đề SRT và ASS|*.srt;*.ass" };
        if (dialog.ShowDialog(this) == true)
        {
            ShowOptionMessage(AddSubtitle(dialog.FileName) ? "Đã thêm " + Path.GetFileName(dialog.FileName) : "Không thể mở phụ đề này.");
            RefreshOptions();
        }
    }

    private void Delay_Click(object sender, RoutedEventArgs e)
    {
        if (!_playback.CanControlVideo || sender is not Button { Tag: string offset }) return;
        var next = _playback.Player.SpuDelay + int.Parse(offset, CultureInfo.InvariantCulture) * 1000L;
        if (!_playback.Player.SetSpuDelay(Math.Clamp(next, -10_000_000, 10_000_000)))
            ShowOptionMessage("Cần chọn một phụ đề để chỉnh độ trễ.");
        RefreshOptions();
    }

    private void ShowOptionMessage(string message)
    {
        OptionMessage.Text = message;
        OptionMessage.Visibility = Visibility.Visible;
    }

    private void Subtitles_Click(object sender, RoutedEventArgs e)
    {
        ShowAdvanced(true);
        OpenOptions(SubtitlePicker, ChoiceKind.Subtitle);
    }

    private void Advanced_Click(object sender, RoutedEventArgs e) => ShowAdvanced(!AdvancedPanel.IsVisible);
    private void Floating_Click(object sender, RoutedEventArgs e) => ToggleFloating();
    private void Restart_Click(object sender, RoutedEventArgs e) => _playback.RestartVideo();
    private void RetryStream_Click(object sender, RoutedEventArgs e) => _playback.RetryStream();
    private async void CancelStream_Click(object sender, RoutedEventArgs e) => await _playback.CancelStreamAsync();

    private static void SetBounds(nint window, NativeRect bounds) => SetWindowPos(window, 0,
        bounds.Left, bounds.Top, bounds.Right - bounds.Left, bounds.Bottom - bounds.Top, KeepZOrder | KeepActivation);

    private void TogglePlay_Click(object sender, RoutedEventArgs e) => _playback.TogglePlay();
    private void SeekBar_SeekRequested(object? sender, double progress) => _playback.Seek(progress);
    private void Fullscreen_Click(object sender, RoutedEventArgs e) => ToggleFullscreen();
    private void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    private void Maximize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    private void Close_Click(object sender, RoutedEventArgs e) => Close();

    protected override async void OnClosing(System.ComponentModel.CancelEventArgs e)
    {
        base.OnClosing(e);
        if (e.Cancel)
            return;

        // Dừng video trước khi giải phóng HWND mà LibVLC đang dùng để vẽ.
        if (_playback.IsVideo && _playback.NeedsAsyncStop)
        {
            e.Cancel = true;
            if (_closing) return;
            _closing = true;
            var stop = _playback.CloseVideoAsync();
            var revision = _playback.SourceRevision;
            await stop;
            _closing = false;
            // Nếu đã mở nguồn khác trong lúc dừng luồng, giữ khung chiếu cho nguồn mới.
            if (!_closed && revision == _playback.SourceRevision) Close();
            return;
        }
        _ = _playback.CloseVideoAsync();
        VideoSurface.MediaPlayer = null;
    }

    protected override void OnClosed(EventArgs e)
    {
        _closed = true;
        _optionsTimer.Stop();
        _playback.TrackChanged -= OnTrackChanged;
        base.OnClosed(e);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeMonitorInfo
    {
        public int Size;
        public NativeRect Monitor;
        public NativeRect WorkArea;
        public uint Flags;
    }

    [DllImport("user32.dll")]
    private static extern nint MonitorFromWindow(nint window, uint flags);

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(nint window);

    [DllImport("user32.dll", EntryPoint = "GetMonitorInfoW")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetMonitorInfo(nint monitor, ref NativeMonitorInfo information);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetWindowRect(nint window, out NativeRect rectangle);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetWindowPos(nint window, nint insertAfter, int x, int y, int width, int height, uint flags);
}
