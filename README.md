# MinPlayer v4 — Pure Rust GPUI Music Pro & Cinema Pro Suite

Ứng dụng desktop nghe nhạc Hi-Res & xem phim điện ảnh thế hệ mới trên Windows được xây dựng **100% Pure Rust GPUI 0.3 DirectX 11 + `minplayer-core` (SQLite WAL + FFmpeg/FFprobe + Axum)** với giao diện **MinDesign v4 (`Aether Studio Pro` · Borealis Emerald)** và nhận diện chính thức **`MinLogo v2.0`**.

## Tính Năng Nổi Bật

- **100% Pure Rust Native GPUI 0.3 DirectX 11 (`crates/minplayer-gpui`):** Khởi động tức thì, nhẹ RAM, mượt 120 FPS (không WebView2, không Electron), hỗ trợ đầy đủ 5 `ThemeMode` chuẩn WCAG AA, kính mờ Windows 11 thật (`Acrylic` / `Mica` / `ClearGlass`), song ngữ **Tiếng Việt / English**, và bộ nút tinh tế `MinDesign v4.1`.
- **Music Pro:** **Aurora Visualizer v3 (Shader/VJ HDR)** — thu âm thanh thực **WASAPI Loopback + FFT 2048 điểm**, bắt nhịp Beat, HDR Bloom & Hậu ảnh với **12 kiểu sóng nhạc × 8 bảng màu** (trích xuất màu bìa nhạc thật), Bảng Chọn Kiểu trực quan, chế độ **Full Stage Đắm chìm**; **Equalizer 10 băng tần** kèm preset & preamp, **Lời bài hát đồng bộ Karaoke (LRCLIB)**, Danh sách phát thông minh, Radio/IPTV `.m3u`, Thống kê nghe nhạc, và cửa sổ **Mini-Player** nổi độc lập.
- **Cinema Pro:** Phát đa rãnh âm thanh & phụ đề `.srt`/`.ass` kính mờ tùy chỉnh, FFmpeg pipeline, A-B Loop, phím tắt nhanh `Ctrl+K` Command Palette, Sleep Timer và Windows SMTC.
- **Bộ cài Pure Rust GPUI `MinSetup v4` (`crates/minplayer-setup`):** Bộ cài đặt 1 tệp SFX không WebView2, cài đặt Per-User không hỏi UAC, tự đăng ký **Windows Open With (12 định dạng âm thanh/video)**, xác thực chữ ký số **Ed25519** và hỗ trợ Gỡ cài đặt sạch (`--uninstall`).

## Khởi Chạy & Kiểm Thử

**Yêu cầu:** Rust stable (`msvc`) và `ffmpeg`/`ffprobe` trong `PATH`.

```powershell
# Chạy ứng dụng chính (MinPlayer.exe)
cargo run -p minplayer-gpui

# Chạy bộ cài MinSetup v4 (MinPlayerSetup.exe)
cargo run -p minplayer-setup

# Kiểm tra Clippy (0 warnings) & toàn bộ Unit Tests
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Biên dịch bản Release (target/release/MinPlayer.exe & MinPlayerSetup.exe)
cargo build --release --workspace
```

## Đóng Gói & Phát Hành

```powershell
# Tạo bản Release + bộ cài NSIS Per-User
powershell -ExecutionPolicy Bypass -File scripts/build-native-release.ps1

# Tạo bộ cài All-in-One Offline MinPlayerSetup GPUI
powershell -ExecutionPolicy Bypass -File scripts/build-aurora-setup.ps1 -SkipMainBuild
```
