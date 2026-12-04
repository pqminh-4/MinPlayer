using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Threading;
using MinPlayer.App.Library;

namespace MinPlayer.App.Music;

internal sealed class MusicDialogs(ContentControl host, UIElement workspace)
{
    private TaskCompletionSource<bool>? _selection;
    public bool IsOpen => _selection is not null;

    public async Task<string?> NameAsync(string title, string initial = "")
    {
        var input = new TextBox { Text = initial, MaxLength = 100, MinHeight = 36, Padding = new Thickness(10, 7, 10, 7),
            Foreground = ColorBrush("TextBrush"), Background = ColorBrush("CanvasBrush"), BorderBrush = ColorBrush("OutlineBrush") };
        AutomationProperties.SetName(input, "Tên playlist");
        return await ShowAsync(title, "Tên playlist", input, () => input.Text.Trim().Length > 0) ? input.Text.Trim() : null;
    }

    public async Task<PlaylistSummary?> PlaylistAsync(IReadOnlyList<PlaylistSummary> choices)
    {
        var picker = new ComboBox { ItemsSource = choices, SelectedIndex = 0 };
        AutomationProperties.SetName(picker, "Playlist đích");
        return await ShowAsync("Thêm vào playlist", "Chọn playlist", picker, () => picker.SelectedItem is not null)
            ? picker.SelectedItem as PlaylistSummary : null;
    }

    public async Task<Uri?> UrlAsync()
    {
        var input = new TextBox
        {
            MaxLength = 8192, Height = 40, VerticalContentAlignment = VerticalAlignment.Center,
            Padding = new Thickness(16, 0, 16, 0), BorderThickness = new Thickness(0),
            CaretBrush = ColorBrush("TextBrush"), Foreground = ColorBrush("TextBrush"), Background = Brushes.Transparent
        };
        AutomationProperties.SetName(input, "URL media");
        AutomationProperties.SetHelpText(input, "Phát liên kết HTTP(S) hoặc HLS trực tiếp.");
        var field = new Border
        {
            Background = new SolidColorBrush(Color.FromRgb(12, 14, 20)), BorderBrush = ColorBrush("OutlineBrush"),
            BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(8)
        };
        var fieldContent = new Grid();
        fieldContent.Children.Add(input);
        var placeholder = new TextBlock
        {
            Text = "https://…", Foreground = ColorBrush("MutedBrush"), Margin = new Thickness(16, 0, 16, 0),
            VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false
        };
        fieldContent.Children.Add(placeholder);
        field.Child = fieldContent;
        input.IsKeyboardFocusedChanged += (_, _) => field.BorderBrush = ColorBrush(input.IsKeyboardFocused ? "TealBrush" : "OutlineBrush");
        input.TextChanged += (_, _) => placeholder.Visibility = input.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        Uri? uri = null;
        return await ShowAsync("Mở URL media", null, input,
            () => (uri = PlaybackSession.ReadStreamAddress(input.Text)) is not null, "Mở URL", field,
            "Phát liên kết HTTP(S) hoặc HLS trực tiếp.", "Nhập một liên kết HTTP hoặc HTTPS hợp lệ.") ? uri : null;
    }

    public void Close() => _selection?.TrySetResult(false);

    private async Task<bool> ShowAsync(string title, string? label, Control input, Func<bool> valid,
        string confirmText = "Lưu", UIElement? field = null, string? hint = null, string? validation = null)
    {
        if (IsOpen) return false;
        var previousFocus = Keyboard.FocusedElement;
        var selection = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        _selection = selection;

        var dimmer = new Grid { Background = new SolidColorBrush(Color.FromArgb(170, 7, 9, 15)) };
        var content = new StackPanel();
        content.Children.Add(new TextBlock { Text = title, FontSize = 20, FontWeight = FontWeights.SemiBold,
            FontFamily = (FontFamily)Application.Current.FindResource("HeadingFont"), Margin = new Thickness(0, 0, 0, 14) });
        if (label is not null)
            content.Children.Add(new TextBlock { Text = label, Foreground = ColorBrush("MutedBrush"), Margin = new Thickness(0, 0, 0, 8) });
        content.Children.Add(field ?? input);
        var feedback = new TextBlock { Text = hint, Foreground = ColorBrush("MutedBrush"), FontSize = 12,
            Margin = new Thickness(0, 4, 0, 0), TextWrapping = TextWrapping.Wrap };
        if (hint is not null)
        {
            AutomationProperties.SetLiveSetting(feedback, AutomationLiveSetting.Polite);
            content.Children.Add(feedback);
        }
        var actions = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 16, 0, 0) };
        var cancel = new Button { Content = "Hủy", Margin = new Thickness(0, 0, 8, 0) };
        var confirm = new Button { Content = confirmText, IsDefault = true, Style = (Style)Application.Current.FindResource("AccentButton") };
        confirm.Click += (_, _) =>
        {
            if (valid()) selection.TrySetResult(true);
            else if (validation is not null)
            {
                feedback.Text = validation;
                feedback.Foreground = new SolidColorBrush(Color.FromRgb(255, 180, 171));
                input.Focus();
            }
        };
        cancel.Click += (_, _) => selection.TrySetResult(false);
        actions.Children.Add(cancel);
        actions.Children.Add(confirm);
        content.Children.Add(actions);
        var sheet = new Border { Background = field is null ? ColorBrush("RailBrush") : new SolidColorBrush(Color.FromRgb(29, 31, 38)),
            BorderBrush = ColorBrush("OutlineBrush"), BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(12), Padding = new Thickness(24), Width = field is null ? 400 : 448, HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center, Child = content };
        AutomationProperties.SetName(sheet, title);
        KeyboardNavigation.SetTabNavigation(sheet, KeyboardNavigationMode.Cycle);
        sheet.PreviewKeyDown += (_, args) =>
        {
            if (args.Key != Key.Escape || input is ComboBox { IsDropDownOpen: true }) return;
            args.Handled = true;
            selection.TrySetResult(false);
        };
        dimmer.Children.Add(sheet);
        // Giữ phím Tab và nội dung nhập trong hộp thoại, rồi trả tiêu điểm về nút vừa mở.
        var previousEffect = workspace.Effect;
        if (field is not null) workspace.Effect = new BlurEffect { Radius = 5, RenderingBias = RenderingBias.Performance };
        workspace.IsEnabled = false;
        host.Content = dimmer;
        host.Visibility = Visibility.Visible;
        try
        {
            await host.Dispatcher.InvokeAsync(() => { input.Focus(); if (input is TextBox text) text.SelectAll(); }, DispatcherPriority.Input);
            return await selection.Task;
        }
        finally
        {
            host.Content = null;
            host.Visibility = Visibility.Collapsed;
            workspace.IsEnabled = true;
            if (field is not null) workspace.Effect = previousEffect;
            _selection = null;
            if (previousFocus is not null) Keyboard.Focus(previousFocus);
        }
    }

    private static Brush ColorBrush(string key) => (Brush)Application.Current.FindResource(key);
}
