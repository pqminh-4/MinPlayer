# MinPlayer v4 — Pure Rust GPUI Music Pro & Cinema Pro Suite

Ứng dụng desktop nghe nhạc Hi-Res & quản lý phim trên Windows được xây dựng **100% Pure Rust GPUI 0.3 DirectX 11 + `minplayer-core` (SQLite WAL + Lofty + FFmpeg/FFprobe + LRCLIB + Ed25519 Auto-Updater)** với giao diện **MinDesign v4 (`Aether Studio Pro` · Borealis Emerald)** và nhận diện chính thức **`MinLogo v2.0`**.

## Tính Năng Hiện Có (v4.2)

- **100% Pure Rust Native GPUI 0.3 DirectX 11 (`crates/minplayer-gpui`):** Khởi động nhanh, nhẹ RAM, không WebView2/Electron, không cần `libmpv.dll`, hỗ trợ đầy đủ 5 `ThemeMode` chuẩn WCAG AA, 6 Moods, kính mờ Windows 11 (`Acrylic` / `Mica` / `ClearGlass`), song ngữ **Tiếng Việt / English**, tự động lưu toàn bộ tùy chọn xuống SQLite và tiết kiệm CPU tối đa khi rảnh.
- **Native WASAPI Render, 0ms Biquad EQ & Gapless/Crossfade:** Engine phát âm thanh nội bộ trực tiếp qua **Windows WASAPI `IAudioRenderClient`**, xử lý **Equalizer 10 băng tần RBJ Biquad + 9 Preset + Preamp + Soft Limiter**, **Volume Boost 0–200%**, **Stereo Balance**, **Night Mode (nén động 4:1)**, **Audio Delay (`J`/`K`)**, **Gapless 0ms & Equal-Power Crossfade (0–12s)** qua bộ đệm Dual-Deck, **Sleep Timer** với **fade-out 10 giây cuối** (15–120 phút hoặc tùy chỉnh) và cấp thẳng PCM nội bộ cho FFT.
- **Music Pro & Aurora Visualizer v3 (Shader/VJ HDR):** Nhận PCM trực tiếp từ Audio Engine nội bộ (tự fallback WASAPI Loopback), **FFT 2048 điểm**, phát hiện nhịp Beat, HDR Bloom & Hậu ảnh với **12 kiểu sóng nhạc × 8 bảng màu** (trích xuất màu bìa nhạc thật), chế độ **Full Stage Toàn màn hình OS (`F`/`Esc`)**, **A-B Loop**, **Lời bài hát đồng bộ Karaoke** (`.lrc` cục bộ / nạp tệp `.lrc` ngoài / tìm lại LRCLIB / tinh chỉnh độ trễ `±0.25s`), **Hàng chờ kéo-thả & Lưu thành Playlist**, **Danh sách phát thường (đổi tên trực tiếp) & Smart Playlists động** (4 preset + bộ tạo/chỉnh sửa quy tắc), **Radio & Video/IPTV `.m3u/.m3u8`** lưu SQLite, **Thống kê nghe thực tế** (Top Nghệ sĩ theo thời lượng nghe thực, Top Thể loại, Biểu đồ 14 ngày, Lịch sử nghe gần đây), bộ phím tắt đầy đủ (`Space`, `←/→`, `↑/↓`, `N/P`, `[ ] \`, `C`, `G/H`, `J/K`, `A`, `S`, `,/.`, `M`, `V`, `F`, `L`, `Ctrl+K`, `Esc`) và cửa sổ **Mini-Player** nổi độc lập (`Alt+Shift+M`) đồng bộ 2 chiều.
- **Native In-App Cinema Pro:** Render khung hình video trực tiếp trên **GPUI Video Canvas** (đồng bộ 0ms với WASAPI Audio Master Clock & hỗ trợ video không có âm thanh, giới hạn FPS thích ứng tốc độ 0.5x–2.0x, tái sử dụng bộ đệm BGRA & giải phóng VRAM DirectX 11 chuẩn `window.drop_image()`), **Toàn màn hình OS (`F`/`Esc`)** kèm **HUD tự ẩn theo chuột**, **Tỉ lệ khung hình (`Auto`/`16:9`/`4:3`/`21:9`/`Fill`)**, **Chụp ảnh khung hình (`S`)**, **Tiếp tục xem (Continue Watching)** & **Nhóm Series / Mùa / Tập**, **Storyboard 6 khung hình thật** bấm để tua tức thì, **A-B Loop**, chuyển đổi đa rãnh âm thanh (`A`), phụ đề nhúng & phụ đề ngoài `.srt`/`.vtt`/`.ass` (hỗ trợ UTF-8/UTF-16 BOM, nhiều dòng chồng thời gian, chỉnh độ trễ `G`/`H`, tùy biến **cỡ chữ / nền kính / màu / vị trí**), và tải **Poster TMDB**.
- **Tích hợp Windows 11 Sâu & Quản lý Thư viện Thông minh:** **Win32 System Tray** (menu VI/EN, tùy chọn **Thu xuống khay hệ thống khi đóng**, phím nóng toàn cục **`Alt+Shift+M`**), **Single-Instance IPC** chuyển tiếp tệp **Windows Open With** vào cửa sổ đang mở, **Windows 11 SMTC** kèm **Timeline Properties** & ảnh bìa bất đồng bộ MTA, **Nhóm Thư viện theo Album / Nghệ sĩ / Thể loại** kèm ảnh bìa cache & thanh tiến trình quét trực tiếp, **Kéo-thả** nhạc/phim/phụ đề/M3U/thư mục, **Tự động theo dõi thư mục (`notify` v9)** tôn trọng phân loại thư mục, tìm kiếm toàn văn **SQLite FTS5 (`Ctrl+K` điều hướng `↑↓`/`Enter`)** và tự kiểm tra cập nhật **Ed25519** ẩn lúc khởi động.
- **Bộ cài Pure Rust GPUI `MinSetup v4` (`crates/minplayer-setup`):** Bộ cài đặt 1 tệp SFX không WebView2, cài đặt Per-User không hỏi UAC, cho phép chọn sẵn giao diện & thư mục media quét lần đầu, tách bạch dữ liệu người dùng (`%APPDATA%\MinPlayer`) khỏi thư mục cài đặt, đăng ký đầy đủ **Windows Open With (12 định dạng âm thanh/video)** trong cả `MinSetup` lẫn NSIS, xác thực chữ ký số **Ed25519** dùng chung nguồn khóa `assets/updater-pubkey.b64` và Gỡ cài đặt sạch (`--uninstall` & NSIS `Uninstall.exe`).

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
