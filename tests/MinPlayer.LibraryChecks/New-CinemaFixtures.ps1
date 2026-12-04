#Requires -Version 7.0
param([string]$Directory = '.\.local\phase4-fixtures')

$ErrorActionPreference = 'Stop'
$artwork = (Resolve-Path (Join-Path $PSScriptRoot '../../src/MinPlayer.App/Assets/aurora-landscape.jpg')).Path
$output = (New-Item -ItemType Directory -Force -Path $Directory).FullName
if (Get-ChildItem -LiteralPath $output -Force | Select-Object -First 1) {
    throw "Chọn một thư mục trống để tạo mẫu phim."
}

function New-Media {
    & ffmpeg -hide_banner -loglevel error -n @args
    if ($LASTEXITCODE -ne 0) { throw "FFmpeg không thể tạo $($args[-1])." }
}

Push-Location $output
try {
    # Tạo mẫu tổng hợp, dùng artwork có sẵn và văn bản tiếng Việt viết cho kiểm thử.
    @'
1
00:00:00,100 --> 00:00:19,000
Cực quang phương Bắc · Tiếng Việt có dấu
'@ | Set-Content -LiteralPath 'Lời thoại ngoài.srt' -Encoding utf8

    @'
[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360
[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,24,&H00FFFFFF,&H000000FF,&H00000000,&H50000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,54,1
[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.10,0:00:19.00,Default,,0,0,0,,Phụ đề rời · Vịnh ánh sáng
'@ | Set-Content -LiteralPath 'Phụ đề.ass' -Encoding utf8

    @'
;FFMETADATA1
title=Cực quang phương Bắc
[CHAPTER]
TIMEBASE=1/1000
START=0
END=9000
title=Mở đầu
[CHAPTER]
TIMEBASE=1/1000
START=9000
END=20000
title=Ánh cực quang
'@ | Set-Content -LiteralPath 'chapters.txt' -Encoding utf8

    New-Media -loop 1 -framerate 24 -i $artwork -f lavfi -i 'sine=frequency=440:sample_rate=48000' -t 20 `
        -vf 'scale=1280:720:force_original_aspect_ratio=increase,crop=1280:720,format=yuv420p' `
        '-c:v' libx264 -threads 3 -preset ultrafast '-c:a' aac -g 48 -movflags +faststart direct.mp4
    New-Media -i direct.mp4 -f lavfi -i 'sine=frequency=660:sample_rate=48000' -i 'Lời thoại ngoài.srt' -i chapters.txt -t 20 `
        -map '0:v' -map '0:a' -map '1:a' -map '2:s' -map_metadata 3 -map_chapters 3 '-c:v' copy '-c:a' aac '-c:s' srt `
        '-metadata:s:a:0' 'title=Nhạc gốc' '-metadata:s:a:1' 'title=Thuyết minh' '-metadata:s:s:0' 'language=vie' '-metadata:s:s:0' 'title=Tiếng Việt' multi.mkv
    New-Media -i direct.mp4 -c copy -hls_time 2 -hls_list_size 0 -hls_playlist_type vod -f hls stream.m3u8
    New-Media -f lavfi -i 'testsrc2=s=640x360:r=24' -f lavfi -i 'sine=frequency=300:sample_rate=48000' -t 7 `
        '-c:v' libx265 -pix_fmt yuv420p -preset ultrafast -x265-params 'pools=2:frame-threads=2:log-level=error' '-c:a' aac hevc.mkv
    New-Media -f lavfi -i 'testsrc2=s=640x360:r=24' -f lavfi -i 'sine=frequency=330:sample_rate=48000' -t 7 `
        '-c:v' libvpx-vp9 -threads 3 -deadline realtime -cpu-used 6 '-c:a' libopus vp9.webm
    New-Media -f lavfi -i 'testsrc2=s=3840x2160:r=30' -f lavfi -i 'sine=frequency=260:sample_rate=48000' -t 10 `
        '-c:v' libx264 -threads 4 -pix_fmt yuv420p -preset ultrafast -crf 22 '-c:a' aac -movflags +faststart 4k.mp4
}
finally {
    Pop-Location
}
