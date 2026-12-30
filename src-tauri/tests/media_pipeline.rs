use minplayer_lib::db::Database;
use minplayer_lib::media::ffmpeg::FfmpegToolkit;
use minplayer_lib::media::scanner::index_single_file;
use std::process::Command;

#[test]
fn test_real_ffmpeg_media_pipeline_end_to_end() {
    let ffmpeg = FfmpegToolkit::detect(None);
    assert!(
        ffmpeg.available,
        "Expected FFmpeg to be installed on this test host"
    );

    let tmp_dir = std::env::temp_dir().join(format!(
        "minplayer_e2e_{}",
        std::process::id()
    ));
    let cache_dir = tmp_dir.join("cache");
    let _ = std::fs::create_dir_all(&cache_dir);

    // 1. Synthesize a real FLAC track with metadata tags
    let flac_path = tmp_dir.join("aurora_song.flac");
    let st1 = Command::new(&ffmpeg.ffmpeg_bin)
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-metadata",
            "title=Bản Giao Hưởng Cực Quang",
            "-metadata",
            "artist=Aurora Ensemble",
            "-metadata",
            "album=Northern Lights",
            "-c:a",
            "flac",
        ])
        .arg(&flac_path)
        .output()
        .expect("Failed to synthesize FLAC");
    assert!(st1.status.success(), "FLAC synthesis failed");

    // 2. Synthesize a real MKV video with embedded SRT subtitle stream
    let srt_path = tmp_dir.join("sub.srt");
    std::fs::write(
        &srt_path,
        "1\n00:00:00,200 --> 00:00:02,500\nXin chào MinPlayer Cinema Pro!\n",
    )
    .unwrap();

    let mkv_path = tmp_dir.join("Aurora.Cinema.S01E02.mkv");
    let st2 = Command::new(&ffmpeg.ffmpeg_bin)
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=3:size=640x360:rate=24",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:duration=3",
            "-i",
        ])
        .arg(&srt_path)
        .args([
            "-map", "0:v", "-map", "1:a", "-map", "2:s",
            "-c:v", "libx264", "-pix_fmt", "yuv420p",
            "-c:a", "aac",
            "-c:s", "srt",
        ])
        .arg(&mkv_path)
        .output()
        .expect("Failed to synthesize MKV");
    assert!(
        st2.status.success(),
        "MKV synthesis failed: {}",
        String::from_utf8_lossy(&st2.stderr)
    );

    // 3. Run full scanner indexing + SQLite FTS5 persistence
    let db = Database::open(tmp_dir.join("test.db")).unwrap();

    let flac_item = index_single_file(&flac_path, &ffmpeg, &cache_dir).expect("Index FLAC");
    assert_eq!(flac_item.media_type, "audio");
    assert_eq!(flac_item.title, "Bản Giao Hưởng Cực Quang");
    assert_eq!(flac_item.artist.as_deref(), Some("Aurora Ensemble"));
    assert!(!flac_item.needs_transcode);
    db.upsert_media_item(&flac_item).unwrap();

    let mkv_item = index_single_file(&mkv_path, &ffmpeg, &cache_dir).expect("Index MKV");
    assert_eq!(mkv_item.media_type, "video");
    assert_eq!(mkv_item.series_name.as_deref(), Some("Aurora Cinema"));
    assert_eq!(mkv_item.season_number, Some(1));
    assert_eq!(mkv_item.episode_number, Some(2));
    // Browser-native 8-bit H.264 + AAC MKV is directly playable in Edge WebView2 over HTTP 206 byte ranges
    assert!(!mkv_item.needs_transcode);
    assert!(!mkv_item.subtitle_tracks.is_empty(), "Expected embedded SRT track");
    assert!(mkv_item.artwork_path.is_some(), "Expected extracted video poster");
    assert!(mkv_item.dominant_color.is_some(), "Expected dominant color from poster");
    db.upsert_media_item(&mkv_item).unwrap();

    // 4. Verify embedded subtitle extraction to WebVTT
    let sub_out = cache_dir.join("extracted.vtt");
    let vtt = ffmpeg
        .extract_embedded_subtitle(&mkv_path, mkv_item.subtitle_tracks[0].stream_index, &sub_out)
        .expect("Subtitle extract");
    assert!(vtt.contains("WEBVTT"));
    assert!(vtt.contains("Xin chào MinPlayer Cinema Pro!"));

    // 5. Verify storyboard thumbnail sprite generation
    let sb = ffmpeg
        .generate_storyboard(
            &mkv_path,
            &mkv_item.id,
            &cache_dir,
            mkv_item.duration_ms,
            "http://127.0.0.1:9999",
            "tok",
        )
        .expect("Storyboard generation");
    assert!(sb.total_frames >= 1);
    assert!(FfmpegToolkit::storyboard_file_path(&cache_dir, &mkv_item.id).exists());

    // 6. Verify SQLite FTS5 Vietnamese search (accented & unaccented) across indexed media
    let found = db.search_media("Giao Hưởng", 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, flac_item.id);
    let found_unaccented = db.search_media("giao huong cuc quang", 10).unwrap();
    assert_eq!(found_unaccented.len(), 1);
    assert_eq!(found_unaccented[0].id, flac_item.id);

    // 7. Synthesize a Multi-Audio Dubbing MKV (3 audio tracks: Original EN + Vietnamese Thuyết Minh + Japanese Dub)
    let multi_mkv = tmp_dir.join("MultiAudio.Dub.Movie.mkv");
    let st3 = Command::new(&ffmpeg.ffmpeg_bin)
        .args([
            "-y",
            "-f", "lavfi", "-i", "testsrc=duration=2:size=640x360:rate=24",
            "-f", "lavfi", "-i", "sine=frequency=220:duration=2",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=2",
            "-f", "lavfi", "-i", "sine=frequency=660:duration=2",
            "-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:a",
            "-c:v", "libx264", "-pix_fmt", "yuv420p",
            "-c:a", "aac",
            "-metadata:s:a:0", "language=eng",
            "-metadata:s:a:0", "title=Original",
            "-metadata:s:a:1", "language=vie",
            "-metadata:s:a:1", "title=Thuyết minh Tiếng Việt",
            "-metadata:s:a:2", "language=jpn",
            "-metadata:s:a:2", "title=Lồng tiếng Nhật",
        ])
        .arg(&multi_mkv)
        .output()
        .expect("Failed to synthesize multi-audio MKV");
    assert!(st3.status.success(), "Multi-audio MKV synthesis failed");

    let multi_item = index_single_file(&multi_mkv, &ffmpeg, &cache_dir).expect("Index multi-audio MKV");
    assert_eq!(multi_item.audio_tracks.len(), 3, "Expected all 3 audio/dubbing tracks");
    assert_eq!(multi_item.audio_tracks[0].language.as_deref(), Some("eng"));
    assert_eq!(multi_item.audio_tracks[1].language.as_deref(), Some("vie"));
    assert_eq!(
        multi_item.audio_tracks[1].title.as_deref(),
        Some("Thuyết minh Tiếng Việt")
    );
    assert_eq!(multi_item.audio_tracks[2].language.as_deref(), Some("jpn"));

    // Verify real FFmpeg remux of Track 1 (Vietnamese Dub) with A/V sync lock flags produces valid MP4 stream bytes
    let track1 = multi_item.audio_tracks.get(1);
    let args = ffmpeg.build_transcode_args(
        &multi_mkv,
        false,
        0.5,
        Some(1),
        multi_item.video_codec.as_deref(),
        multi_item.video_pix_fmt.as_deref(),
        track1.map(|t| t.codec.as_str()),
        track1.and_then(|t| t.channels),
        multi_item.container.as_deref(),
    );
    let remux_out = Command::new(&ffmpeg.ffmpeg_bin)
        .args(&args)
        .output()
        .expect("Failed to execute FFmpeg A/V sync remux");
    assert!(
        remux_out.status.success(),
        "FFmpeg remux failed: {}",
        String::from_utf8_lossy(&remux_out.stderr)
    );
    assert!(
        remux_out.stdout.len() > 4096 && remux_out.stdout.windows(4).any(|w| w == b"ftyp"),
        "Expected valid fragmented MP4 stream output with ftyp box"
    );

    // Cleanup temp artifacts
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
