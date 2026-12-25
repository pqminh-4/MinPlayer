# MinPlayer v4 — Pure Rust GPUI Music Pro & Cinema Pro Suite

Ứng dụng desktop nghe nhạc Hi-Res & quản lý phim trên Windows được xây dựng **100% Pure Rust GPUI 0.3 DirectX 11 + `minplayer-core` (SQLite WAL + Lofty + FFmpeg/FFprobe + LRCLIB + Ed25519 Auto-Updater)** với giao diện **MinDesign v4 (`Aether Studio Pro` · Borealis Emerald)** và nhận diện chính thức **`MinLogo v2.0`**.

## Tính Năng Hiện Có (v4.1)

- **100% Pure Rust Native GPUI 0.3 DirectX 11 (`crates/minplayer-gpui`):** Khởi động nhanh, nhẹ RAM, không WebView2/Electron, không cần `libmpv.dll`, hỗ trợ đầy đủ 5 `ThemeMode` chuẩn WCAG AA, 6 Moods, kính mờ Windows 11 (`Acrylic` / `Mica` / `ClearGlass`), song ngữ **Tiếng Việt / English**, tự động lưu toàn bộ tùy chọn xuống SQLite.
- **Native WASAPI Render & Realtime 10-Band Biquad EQ (0ms):** Engine phát âm thanh nội bộ trực tiếp qua **Windows WASAPI `IAudioRenderClient`**, xử lý **Equalizer 10 băng tần RBJ Biquad + Preamp + Soft Limiter** theo thời gian thực không ngắt nhạc (0ms latency), âm lượng/tắt tiếng mượt không click/pop và cấp thẳng PCM nội bộ cho FFT.
- **Music Pro & Aurora Visualizer v3 (Shader/VJ HDR):** Nhận PCM trực tiếp từ Audio Engine nội bộ (tự fallback WASAPI Loopback), **FFT 2048 điểm**, phát hiện nhịp Beat, HDR Bloom & Hậu ảnh với **12 kiểu sóng nhạc × 8 bảng màu** (trích xuất màu bìa nhạc thật), chế độ **Full Stage Đắm chìm**, **A-B Loop**, **Lời bài hát đồng bộ Karaoke** (`.lrc` cục bộ / nhúng / LRCLIB), **Danh sách phát thường & Smart Playlists động** (4 preset 1 chạm + bộ tạo quy tắc tùy chỉnh theo Loại media / Yêu thích / Lượt phát / Thể loại / Nghệ sĩ / Sắp xếp), **Radio/IPTV `.m3u/.m3u8`** lưu SQLite (tự nối lại HTTP reconnect), **Thống kê nghe thực tế** (Top Nghệ sĩ, Top Thể loại, Biểu đồ 14 ngày), Sleep Timer, bộ phím tắt đầy đủ (`Space`, `←/→`, `↑/↓`, `N/P`, `[ ] \`, `C`, `M`, `V`, `F`, `L`, `Ctrl+K`, `Esc`) và cửa sổ **Mini-Player** nổi độc lập (ảnh bìa, sóng nhạc, lời bài hát, tua & âm lượng/Mute).
- **Native In-App Cinema Pro:** Render khung hình video trực tiếp trên **GPUI Video Canvas** (chuẩn 30 FPS CFR chống trôi VFR, đồng bộ 0ms với WASAPI Audio Master Clock & hỗ trợ cả video không có âm thanh, giải phóng VRAM chuẩn `window.drop_image()`, chọn chất lượng **720p Mượt / 1080p Siêu nét** & Toàn khung Phim), **Storyboard khung hình thật** bấm để tua tức thì, **A-B Loop**, chuyển đổi đa rãnh âm thanh, phụ đề nhúng & phụ đề ngoài `.srt`/`.vtt`/`.ass` (hỗ trợ UTF-8/UTF-16 BOM, chỉnh độ trễ `±100ms`, tùy biến **cỡ chữ / nền kính / màu / vị trí**), tải **Poster TMDB** & trích xuất màu chủ đạo, tự động nhớ vị trí xem dở.
- **Tích hợp Windows 11 Sâu & Quản lý Thư viện Thông minh:** **Windows 11 SMTC** (`SystemMediaTransportControls`) điều khiển bằng phím media bàn phím/Bluetooth & Media Flyout kèm ảnh bìa tải bất đồng bộ MTA, **Kéo-thả trực tiếp** tệp nhạc/phim/phụ đề/M3U hoặc thư mục vào cửa sổ, **Tự động theo dõi thư mục (`notify` v9)** có debounce 1.4s tự đồng bộ khi thêm/sửa/xóa, tìm kiếm toàn văn **SQLite FTS5 (`Ctrl+K`)** và hỗ trợ **Windows Open With** (`MinPlayer.exe <file>`).
- **Bộ cài Pure Rust GPUI `MinSetup v4` (`crates/minplayer-setup`):** Bộ cài đặt 1 tệp SFX không WebView2, cài đặt Per-User không hỏi UAC, tách bạch dữ liệu người dùng (`%APPDATA%\MinPlayer`) khỏi thư mục cài đặt, tự đăng ký **Windows Open With (12 định dạng âm thanh/video)**, xác thực chữ ký số **Ed25519** và Gỡ cài đặt sạch (`--uninstall` & NSIS `Uninstall.exe`).

## Khởi Chạy & Kiểm Thử

**Yêu cầu:** Rust stable (`msvc`) và `ffmpeg`/`ffprobe` trong `PATH` (hoặc chọn `ffmpeg.exe` trong *Cài đặt*).

```powershell
# Chạy ứng dụng chính (MinPlayer.exe)
cargo run -p minplayer-gpui

# Chạy bộ cài MinSetup v4 (MinPlayerSetup.exe)
cargo run -p minplayer-setup

# Kiểm tra Clippy (0 warnings) & toàn bộ Unit/Integration Tests
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Biên dịch bản Release & Smoke Test
cargo build --release --workspace
.\target\release\MinPlayer.exe --smoke-test
.\target\release\MinPlayerSetup.exe --smoke-test
```

## Đóng Gói & Phát Hành

```powershell
# Tạo bản Release + bộ cài NSIS Per-User
powershell -ExecutionPolicy Bypass -File scripts/build-native-release.ps1

# Tạo bộ cài All-in-One Offline MinPlayerSetup GPUI
powershell -ExecutionPolicy Bypass -File scripts/build-aurora-setup.ps1 -SkipMainBuild

# Kiểm tra tính nhất quán khóa Ed25519
powershell -ExecutionPolicy Bypass -File scripts/test-local-updater.ps1 -PubkeyConsistencyOnly
```
