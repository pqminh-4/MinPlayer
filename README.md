# MinPlayer — Sequoia Craft Music & Cinema Suite

Ứng dụng desktop nghe nhạc Hi-Res & xem phim điện ảnh bản địa trên Windows 10/11, được xây dựng bằng **Tauri v2 + React 19 + TypeScript + Rust Media Engine (SQLite FTS5 + FFmpeg/FFprobe + Axum)** theo ngôn ngữ thiết kế **macOS Sequoia / Arc Tactile Craft** tinh gọn và sắc nét.

## Tính Năng Nổi Bật

- **Giao diện Sequoia Craft (Dark / Light / System):** 3 chế độ hiển thị (*Neutral Graphite Dark*, *Warm Porcelain Light*, *Theo hệ thống Windows*), hiệu ứng **Windows 11 Mica** chân thực, phủ tông màu bìa đĩa nhẹ (Album Tint), chế độ máy yếu (*Low-Spec Mode*), đạt chuẩn tương phản WCAG AA và song ngữ hoàn chỉnh **Tiếng Việt / English**.
- **Music Pro:** Bộ máy âm thanh **Dual-Deck Web Audio API** hỗ trợ **Crossfade** thông minh, **Equalizer 10 băng tần** (9 preset + Bass Boost + Balance + Night Mode), **Volume Boost tới 200%**, **8 chế độ Audio Visualizer 60fps** (hỗ trợ cả Dark & Light Mode, 6 bảng màu), **Lời bài hát đồng bộ Karaoke** (`.lrc` / nhúng / tùy chọn **LRCLIB**), sắp xếp album theo số bài & khôi phục phiên nghe dở.
- **Cinema Pro:** **Direct Play lạc quan** (không bắt buộc cài sẵn FFmpeg cho `.mp4`/`.m4v`/`.webm`/`.mkv` chuẩn WebView2 qua `HTTP 206`), tự động **FFmpeg Fast-Remux / Smart Transcode** tăng tốc phần cứng GPU (`NVENC` / `QSV` / `AMF`) cho HEVC/10-bit/AC3/DTS/đa luồng âm thanh, hỗ trợ **HLS.js** (`.m3u8`), **Ambient Glow**, trình phụ đề kính mờ tùy chỉnh đầy đủ (`.srt`/`.vtt`/`.ass`, giải mã cả UTF-8/UTF-16/Windows-1258, vị trí đáy, viền chữ, độ trễ `G`/`H`), **Thumbnail Preview**, **A-B Loop**, chụp khung hình (`S`), chỉnh âm lượng bằng phím `↑`/`↓` & cuộn chuột, gom nhóm phim bộ & tự nhớ vị trí xem dở.
- **Thư viện, Trực tuyến & Hệ thống Windows:** Tự quét thư mục + theo dõi tệp thời gian thực (`notify`), tìm kiếm tức thì `Ctrl+K` hỗ trợ **Tiếng Việt không dấu (`đ→d`, dấu kép)**, Radio/IPTV `.m3u` không cắt ngầm kênh kèm tìm kiếm/lọc nhóm, Smart Playlists tùy biến quy tắc, Thống kê & Quản lý bộ nhớ đệm, cửa sổ **Mini-Player** nổi, Windows SMTC Media Keys, System Tray, Sleep Timer, Portable Mode (`portable.flag`) và kéo-thả tệp trực tiếp.
- **Cài đặt & Tự cập nhật ký số Ed25519:** Trình cài đặt **MinPlayer Aurora Setup All-in-One Offline** (Per-User không hỏi UAC, tự đóng tiến trình chạy nền khi nâng cấp, dọn sạch Registry & Shortcut khi gỡ cài đặt) và **Auto-Updater ký số Ed25519** từ GitHub Releases (`latest.json`).

> **Lưu ý về FFmpeg:** MinPlayer chạy ngay trên máy Windows sạch không cần cài FFmpeg đối với nhạc và video `.mp4`/`.webm`/`.mkv` chuẩn. Để bật đầy đủ tạo poster tự động, Thumbnail Preview và phát các định dạng HEVC/10-bit/AC3/DTS/AVI/MOV/WMA, chỉ cần cài FFmpeg (`winget install Gyan.FFmpeg`) hoặc chọn tệp `ffmpeg.exe` trong **Cài đặt → Bộ máy phát & FFmpeg**.

## Khởi Chạy Phát Triển (Development)

**Yêu cầu:** Node.js 22+, `pnpm`, Rust stable (`msvc`). Khuyến nghị cài thêm `ffmpeg`/`ffprobe` để chạy kiểm thử pipeline video đầy đủ.

```powershell
pnpm install
pnpm tauri dev
```

## Kiểm Thử Tự Động

```powershell
# Frontend typecheck, unit tests (Vitest) & build
pnpm exec tsc -b --noEmit
pnpm test
pnpm run build

# Rust Clippy & unit/integration tests
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# Aurora Setup Bootstrapper tests & checks
pnpm --dir setup-bootstrapper test
cargo clippy --manifest-path setup-bootstrapper/src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path setup-bootstrapper/src-tauri/Cargo.toml

# Xác minh ký số Ed25519 & latest.json cục bộ
powershell -ExecutionPolicy Bypass -File scripts/test-local-updater.ps1
```

## Phát Hành Phiên Bản Mới (GitHub Actions Auto-Update)

1. Cập nhật số `version` đồng bộ trong cả 6 tệp: `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `setup-bootstrapper/package.json`, `setup-bootstrapper/src-tauri/Cargo.toml`, và `setup-bootstrapper/src-tauri/tauri.conf.json`.
2. Commit và đẩy tag:
   ```powershell
   git tag v4.4.0
   git push origin main --tags
   ```
3. Workflow `.github/workflows/release.yml` sẽ tự động biên dịch bộ cài Windows NSIS, ký Ed25519, đóng gói `MinPlayer-Aurora-Setup-v<version>.exe` và xuất bản kèm `latest.json` lên GitHub Releases.

> **Lưu ý:** Phiên bản MinPlayer cũ (WPF/.NET) được lưu trữ an toàn tại nhánh [`legacy-wpf`](../../tree/legacy-wpf).
