using MinPlayer.App.Library;

namespace MinPlayer.App.Music;

internal enum RepeatMode { Off, All, One }
internal sealed record QueueSong(string Slot, MediaItem Track)
{
    public string Title => Track.Title;
    public string Detail => string.Join(" · ", new[] { Track.Artist, Track.Format, Track.DurationLabel }.Where(s => s.Length > 0));
    public override string ToString() => Title;
}

internal sealed record MusicPreferences(string? Cursor = null, bool Shuffle = false, RepeatMode Repeat = RepeatMode.Off,
    bool Equalizer = false, float[]? Gain = null, float Preamp = 0, string? Output = null);

internal sealed class MusicQueue(IEnumerable<QueueSong> items, string? cursor, Random? random = null)
{
    private readonly List<QueueSong> _items = [.. items];
    private readonly Random _random = random ?? Random.Shared;
    private readonly List<string> _shuffleBack = [];
    private readonly HashSet<string> _heard = new(StringComparer.Ordinal);

    public IReadOnlyList<QueueSong> Items => _items;
    public string? Cursor { get; private set; } = cursor;
    public QueueSong? Current => _items.FirstOrDefault(item => item.Slot == Cursor);

    public QueueSong? Reset(IEnumerable<MediaItem> tracks, int initialIndex)
    {
        _items.Clear();
        _items.AddRange(tracks.Select(NewSong));
        ResetShuffle();
        Select(initialIndex >= 0 && initialIndex < _items.Count ? _items[initialIndex] : null);
        return Current;
    }

    public void Append(MediaItem track) => _items.Add(NewSong(track));

    public void Remove(string slot)
    {
        _items.RemoveAll(item => item.Slot == slot);
        _heard.Remove(slot);
        _shuffleBack.RemoveAll(id => id == slot);
        if (Cursor == slot)
            Cursor = null;
    }

    public bool Move(string slot, int target)
    {
        var index = _items.FindIndex(item => item.Slot == slot);
        if (index < 0 || _items.Count < 2) return false;
        target = Math.Clamp(target, 0, _items.Count - 1);
        if (index == target) return false;
        var item = _items[index];
        _items.RemoveAt(index);
        _items.Insert(target, item);
        return true;
    }

    public void Select(QueueSong? item)
    {
        Cursor = item?.Slot;
        if (Cursor is { } slot)
            _heard.Add(slot);
    }

    public QueueSong? Advance(int direction, bool automatic, bool shuffle, RepeatMode repeat, ISet<string> excluded)
    {
        if (_items.Count == 0) return null;
        if (automatic && repeat == RepeatMode.One && Current is { } repeatItem && !excluded.Contains(repeatItem.Slot))
            return repeatItem;
        if (Cursor is null)
            return _items.FirstOrDefault(item => !excluded.Contains(item.Slot));
        if (shuffle)
            return ShuffleNext(direction, repeat, excluded);

        var current = _items.FindIndex(item => item.Slot == Cursor);
        for (var step = 1; step <= _items.Count; step++)
        {
            var index = current + step * direction;
            if (index < 0 || index >= _items.Count)
            {
                if (repeat != RepeatMode.All) return null;
                index = (index + _items.Count) % _items.Count;
            }
            if (!excluded.Contains(_items[index].Slot))
                return _items[index];
        }
        return null;
    }

    public void ResetShuffle()
    {
        _heard.Clear();
        _shuffleBack.Clear();
        if (Cursor is { } slot) _heard.Add(slot);
    }

    private QueueSong? ShuffleNext(int direction, RepeatMode repeat, ISet<string> excluded)
    {
        if (direction < 0)
        {
            while (_shuffleBack.Count > 0)
            {
                var slot = _shuffleBack[^1];
                _shuffleBack.RemoveAt(_shuffleBack.Count - 1);
                if (!excluded.Contains(slot) && _items.FirstOrDefault(item => item.Slot == slot) is { } previous)
                    return previous;
            }
            return null;
        }

        var candidates = _items.Where(item => !_heard.Contains(item.Slot) && !excluded.Contains(item.Slot)).ToList();
        if (candidates.Count == 0 && repeat == RepeatMode.All)
        {
            _heard.Clear();
            candidates = _items.Where(item => item.Slot != Cursor && !excluded.Contains(item.Slot)).ToList();
            if (candidates.Count == 0 && Current is { } current && !excluded.Contains(current.Slot))
                return current;
        }
        if (candidates.Count == 0) return null;
        if (Cursor is { } old) _shuffleBack.Add(old);
        return candidates[_random.Next(candidates.Count)];
    }

    private static QueueSong NewSong(MediaItem track) => new(Guid.NewGuid().ToString("N"), track);
}
