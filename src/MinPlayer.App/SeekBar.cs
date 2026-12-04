using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace MinPlayer.App;

public sealed class SeekBar : Slider
{
    public static readonly DependencyProperty ProgressProperty = DependencyProperty.Register(
        nameof(Progress), typeof(double), typeof(SeekBar), new PropertyMetadata(0d, OnPlaybackProgressChanged));

    private bool _isDragging;
    private bool _isSyncing;

    public SeekBar()
    {
        AddHandler(Thumb.DragStartedEvent, new DragStartedEventHandler(OnDragStarted));
        AddHandler(Thumb.DragCompletedEvent, new DragCompletedEventHandler(OnDragCompleted));
    }

    public event EventHandler<double>? SeekRequested;

    public double Progress
    {
        get => (double)GetValue(ProgressProperty);
        set => SetValue(ProgressProperty, value);
    }

    protected override void OnValueChanged(double oldValue, double newValue)
    {
        base.OnValueChanged(oldValue, newValue);
        if (IsEnabled && !_isSyncing && !_isDragging)
            SeekRequested?.Invoke(this, newValue);
    }

    private static void OnPlaybackProgressChanged(DependencyObject sender, DependencyPropertyChangedEventArgs e)
    {
        var bar = (SeekBar)sender;
        if (!bar._isDragging)
            bar.SyncFromPlayback();
    }

    private void OnDragStarted(object sender, DragStartedEventArgs e) => _isDragging = true;

    private void OnDragCompleted(object sender, DragCompletedEventArgs e)
    {
        _isDragging = false;
        if (e.Canceled)
            SyncFromPlayback();
        else
            SeekRequested?.Invoke(this, Value);
    }

    private void SyncFromPlayback()
    {
        // Đồng bộ thanh tua theo bộ phát mà không phát lệnh tua ngược lại.
        _isSyncing = true;
        try
        {
            SetCurrentValue(ValueProperty, Progress);
        }
        finally
        {
            _isSyncing = false;
        }
    }
}
