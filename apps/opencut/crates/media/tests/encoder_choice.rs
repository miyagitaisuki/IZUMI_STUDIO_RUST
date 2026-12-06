//! Chọn encoder NVENC/x264 (Mục 5.5 PR 2) mà không cần GPU: mọi yêu cầu phải tạo được file,
//! và encoder thực tế được báo đúng qua `codec_name`.

use opencut_media::{Error, VideoCodec, VideoSettings, VideoWriter, nvenc_options};

fn settings(codec: VideoCodec) -> VideoSettings {
    VideoSettings {
        width: 320,
        height: 240,
        fps: 10,
        codec,
        bit_rate: 200_000,
    }
}

#[test]
fn nvenc_options_are_the_approved_preset() {
    let preview = nvenc_options(19);
    assert!(preview.contains(&("preset", "p6".to_owned())));
    assert!(preview.contains(&("rc", "vbr".to_owned())));
    assert!(preview.contains(&("cq", "19".to_owned())));
    assert!(preview.contains(&("spatial-aq", "1".to_owned())));
    assert!(preview.contains(&("temporal-aq", "1".to_owned())));
    assert!(nvenc_options(25).contains(&("cq", "25".to_owned())));
}

#[test]
fn nvenc_request_falls_back_when_no_gpu_and_names_the_encoder_used() {
    let dir = std::env::temp_dir().join(format!("opencut-encoder-choice-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    // Safety: this binary has one test that reads the config dir; no other thread touches it.
    unsafe { std::env::set_var("OPENCUT_CONFIG_DIR", &dir) };

    for cq in [19, 25] {
        let path = dir.join(format!("nvenc-cq{cq}.mp4"));
        let writer = VideoWriter::create(&path, &settings(VideoCodec::NvencHq { cq }), None);
        // Whichever encoder opens, the request must produce a writer and say which one it is.
        let writer = writer.expect("NVENC request must fall back, never fail");
        let name = writer.codec_name();
        assert!(
            ["h264_nvenc", "libopenh264", "h264_mf", "mpeg4"].contains(&name),
            "unexpected encoder {name}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn x264_request_is_x264_or_a_clear_missing_encoder_error() {
    let dir = std::env::temp_dir().join(format!("opencut-x264-choice-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let result = VideoWriter::create(dir.join("x264.mp4"), &settings(VideoCodec::X264), None);
    match result {
        Ok(writer) => assert_eq!(writer.codec_name(), "libx264"),
        Err(Error::NoEncoder(what)) => assert!(what.contains("libx264"), "{what}"),
        Err(other) => panic!("unexpected error: {other}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
