# MinPlayer — Aurora Frosted Glass Media Suite

Ứng dụng desktop nghe nhạc Hi-Res & xem phim điện ảnh thế hệ mới trên Windows được xây dựng bằng **Tauri v2 + React 19 + TypeScript + Rust Media Engine (SQLite FTS5 + FFmpeg/FFprobe + Axum)** với giao diện **Kính Mờ Aurora (Aurora Frosted Glass)** sang trọng và tương lai.

## Tính Năng Nổi Bật

- **Giao diện Kính Mờ Aurora (Aurora Frosted Glass):** 6 bảng màu cực quang (*Borealis Cyan, Nebula Violet, Solar Rose, Emerald Prism, Obsidian Gold, Adaptive Aurora*), nền cực quang phản ứng theo nhịp Bass nhạc & khung hình phim (*Ambilight*), cửa sổ không viền + Windows Acrylic Vibrancy, song ngữ **Tiếng Việt / English**.
- **Music Pro:** Bộ máy âm thanh **Dual-Deck Web Audio API** hỗ trợ **Crossfade** mượt mà, **Equalizer 10 băng tần** kèm 9 preset, **Bass Boost**, **Volume Boost tới 200%**, **Audio Visualizer 60fps 3 chế độ**, **Lời bài hát đồng bộ Karaoke** (`.lrc` / nhúng / tự tìm **LRCLIB**), màn hình Now Playing toàn màn hình và kho nhạc ảo hóa 60fps.
- **Cinema Pro:** Phát mượt MP4/WebM trực tiếp (`HTTP 206`) và tự động **FFmpeg Fast-Remux / Smart Transcode** cho `.mkv`/HEVC/AC3/DTS, hỗ trợ **HLS.js** (`.m3u8`), **Ambient Glow** thời gian thực, trình hiển thị phụ đề kính mờ tùy chỉnh (`.srt`/`.vtt`/`.ass` + độ trễ phím `G`/`H`), **Thumbnail Preview** khi rê chuột trên thanh tua, **A-B Loop**, chụp ảnh khung hình (`S`), gom nhóm phim bộ & tự nhớ vị trí xem dở.
- **Thư viện, Trực tuyến & Hệ thống Windows:** Tự quét thư mục + theo dõi tệp thời gian thực (`notify`), tìm kiếm tức thì `Ctrl+K` (SQLite FTS5), Radio/IPTV `.m3u`, Smart Playlists, Thống kê, cửa sổ **Mini-Player** nổi, Windows SMTC Media Keys, System Tray, Sleep Timer và kéo-thả tệp bất kỳ vào cửa sổ.
- **Tự động cập nhật ký số Ed25519 (Auto-Updater):** Kiểm tra nền & thủ công từ **GitHub Releases**, xác thực chữ ký số mật mã **Ed25519**, tự tải và cài đặt bằng trình cài đặt **Windows NSIS (`currentUser` + `passive`)** không hỏi quyền Admin UAC.

## Khởi Chạy Phát Triển (Development)

**Yêu cầu:** Node.js 22+, `pnpm`, Rust stable (`msvc`), và `ffmpeg`/`ffprobe` trong `PATH`.

```powershell
pnpm install
pnpm tauri dev
```

## Kiểm Thử Tự Động

```powershell
# Frontend unit tests (Vitest)
pnpm test

# Rust unit tests & Real FFmpeg E2E Media Pipeline test
cargo test --manifest-path src-tauri/Cargo.toml

# Xác minh ký số Ed25519 & latest.json cục bộ
powershell -ExecutionPolicy Bypass -File scripts/test-local-updater.ps1
```

## Phát Hành Phiên Bản Mới (GitHub Actions Auto-Update)

1. Cập nhật số `version` (ví dụ `1.0.1` → `1.1.0`) đồng bộ trong cả 6 tệp: `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `setup-bootstrapper/package.json`, `setup-bootstrapper/src-tauri/Cargo.toml`, và `setup-bootstrapper/src-tauri/tauri.conf.json`.
2. Commit và đẩy tag:
   ```powershell
   git tag v1.1.0
   git push origin main --tags
   ```
3. Workflow `.github/workflows/release.yml` sẽ tự động biên dịch bộ cài Windows NSIS, ký Ed25519 và xuất bản kèm `latest.json` lên GitHub Releases.

> **Lưu ý:** Phiên bản MinPlayer cũ (WPF/.NET) được lưu trữ an toàn tại nhánh [`legacy-wpf`](../../tree/legacy-wpf).
