# MinPlayer

MinPlayer là ứng dụng Windows 11 x64 để nghe nhạc và xem phim, với giao diện Aurora tối bằng tiếng Việt. Thư viện cục bộ lưu playlist, hàng đợi, yêu thích, lịch sử nghe và vị trí xem phim. Ứng dụng cũng hỗ trợ phát media từ URL trực tiếp.

Trong **Cài đặt → Cập nhật**, bấm **Kiểm tra cập nhật** để xem bản ổn định mới nhất. Khi có bản mới, chọn **Mở trang tải** để xem bộ cài trên GitHub Releases.

## Chạy bản thử

Cần .NET 10 SDK trên Windows x64. NuGet lấy các gói VideoLAN khi khôi phục và đưa thư viện native vào đầu ra.

```powershell
dotnet restore .\MinPlayer.slnx
dotnet build .\MinPlayer.slnx -c Release
dotnet run --project .\src\MinPlayer.App\MinPlayer.App.csproj -c Release
```

Bấm **Mở tệp** hoặc `Ctrl+O` để mở tệp, hoặc kéo thả tệp và thư mục vào cửa sổ. Thêm thư mục từ Trang chủ, trang thư viện hoặc Cài đặt. Nút **Quét ngay** trong Cài đặt kiểm tra lại các thư mục đã thêm. Với mục thiếu, **Định vị lại** cập nhật đường dẫn và giữ lịch sử. Dữ liệu chỉ mục và ảnh xem trước nằm trong `%LocalAppData%\MinPlayer`.

Trong cửa sổ Trình chiếu, `F11` chuyển toàn màn hình và `Esc` quay lại chế độ cửa sổ. Dùng `Ctrl+F` trong trang thư viện để tìm kiếm. Có thể truyền nhiều đường dẫn tệp sau `--` khi dùng `dotnet run`.

## Nghe nhạc

- Phát theo thư viện, album, nghệ sĩ hoặc playlist. Menu của bài hát cho phép thêm vào hàng đợi, yêu thích hoặc playlist. Màn **Đang phát** có tay nắm kéo và nút mũi tên để đổi thứ tự hàng đợi.
- Playlist hỗ trợ nhập và xuất M3U8 UTF-8 cho tệp nhạc cục bộ. Hàng đợi, playlist và tùy chọn EQ được lưu tự động.
- Đặt tệp LRC cùng tên cạnh tệp nhạc để tự nạp, hoặc dùng **Mở LRC**. Phần **Điều khiển âm thanh** có EQ 10 băng, thiết bị đầu ra và hẹn giờ tạm dừng.
- Dùng phím media Windows để phát, tạm dừng và chuyển bài. Trong app, dùng `Ctrl+S` để trộn, `Ctrl+R` để đổi chế độ lặp và `F` để bật hoặc bỏ yêu thích bài hiện tại.

## Xem phim và mở URL

- Trong **Trình chiếu**, bấm **Nâng cao** để đổi tốc độ, tỷ lệ khung hình, chapter, track âm thanh và phụ đề. **Mở SRT/ASS** nạp phụ đề rời. Hai nút độ trễ chỉnh từng 100 ms.
- **Cửa sổ nổi** ghim phim lên trên các cửa sổ khác. `Esc` hoặc **Thoát cửa sổ nổi** trở về kích thước trước đó.
- Mở từ **Tiếp tục xem** trên Trang chủ để quay lại mốc đã lưu. **Phát từ đầu** tua về đầu phim.
- Bấm **Mở URL** hoặc `Ctrl+L` để phát từ liên kết HTTP(S) và HLS không DRM. Khi nguồn mất kết nối, bấm **Thử lại** để kết nối lại.

## Kiểm tra thư viện

Chạy dự án kiểm tra với một MP3 có ảnh bìa và một MP4. Bộ kiểm tra ghi dữ liệu mẫu vào một thư mục con mới, kiểm tra tình huống tệp hỏng và mất thư mục, rồi đo P95 tìm kiếm trên 10.000 mục.

```powershell
dotnet run --project .\tests\MinPlayer.LibraryChecks -c Release -- .\.local\checks 'D:\Media\Mau.mp3' 'D:\Media\Mau.mp4'
```

Để kiểm tra phát nhạc và trạng thái lưu, đưa đúng một tệp của mỗi định dạng MP3, FLAC, WAV, M4A và Ogg vào thư mục mẫu.

```powershell
dotnet run --project .\tests\MinPlayer.LibraryChecks -c Release -- --music .\.local\checks 'D:\Media\MauAmThanh'
```

Chạy bộ kiểm thử Trình chiếu trên Windows có phiên giao diện tương tác, PowerShell 7 và FFmpeg. Script tạo mẫu trong một thư mục mới. Bộ kiểm thử mở cửa sổ video native và khởi động máy chủ loopback cho kịch bản HTTP và HLS.

```powershell
.\tests\MinPlayer.LibraryChecks\New-CinemaFixtures.ps1 -Directory .\.local\samples-cinema
dotnet run --project .\tests\MinPlayer.LibraryChecks -c Release -- --cinema .\.local\checks .\.local\samples-cinema
```

## Bộ cài thử Windows

Chạy PowerShell 7 và Inno Setup 7 để tạo bộ cài tự chứa cho Windows 11 x64. Bộ cài dùng thư mục `%LocalAppData%\Programs\MinPlayer`. Chương trình gỡ cài đặt giữ thư viện trong `%LocalAppData%\MinPlayer`.

```powershell
dotnet build .\MinPlayer.slnx -c Release
dotnet test .\MinPlayer.slnx -c Release
.\packaging\Build-TrialInstaller.ps1 -Build 3
```

Bộ cài thử nằm trong `artifacts\installer`. Script `tests\Installer\Check-TrialInstaller.ps1` kiểm tra cài mới, phát tệp cục bộ, nâng cấp và gỡ cài. Trong Windows Sandbox tắt mạng, gắn thư mục có hai bộ cài đã chọn, `Offline.mp3` và `Offline.mp4` tại `C:\MinPlayerInput`, cùng thư mục ghi kết quả tại `C:\MinPlayerResult`. Hai tham số `-PreviousVersion` và `-CandidateVersion` chọn phiên bản dùng để thử nâng cấp.

## Xác minh bộ cài phát hành

Sau khi `v1.0.0` xuất hiện trên GitHub Releases, chạy `packaging\Verify-ReleaseInstaller.ps1` bằng PowerShell 7. Truyền dấu vân tay chứng chỉ do chủ thể phát hành xác nhận vào `-SigningThumbprint`. Script dùng GitHub CLI để tải bộ cài và `SHA256SUMS.txt`, rồi dùng SignTool để kiểm tra chữ ký và dấu thời gian.

## Thiết kế và tài nguyên

- Project Aurora Desktop chứa các màn hình MinPlayer, trạng thái URL và bảng tùy chọn Trình chiếu. Logo, artwork và token Aurora trong app lấy từ dự án này. [MinPlayer trên Stitch](https://stitch.withgoogle.com/projects/871403322569161171)
- Giấy phép MIT áp dụng cho mã MinPlayer. Font Be Vietnam Pro và Inter giữ giấy phép OFL đi kèm trong `Assets/Fonts`. Biểu tượng Material Symbols giữ giấy phép Apache 2.0 trong `Assets`. Các gói VideoLAN, SQLite và TagLibSharp giữ giấy phép từ nhà cung cấp.
- Bộ cài kèm [thông báo giấy phép bên thứ ba](packaging/THIRD-PARTY-NOTICES.md) và các văn bản giấy phép tương ứng.
