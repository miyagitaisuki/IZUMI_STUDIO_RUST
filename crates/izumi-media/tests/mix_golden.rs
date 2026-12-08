//! `izumi-media::mix` phải sinh đúng từng đối số ffmpeg của `lesson_audio.py mix`.
//! Golden: `tests/golden/mix_args.json`, sinh bằng `python3 tools/gen_mix_golden.py`.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_media::mix::{
    chalk_events, chapter_times, mix_args, pick_music, sfx_events, MixSpec, SfxSource,
    DEFAULT_DUCK_RATIO, DEFAULT_DUCK_THRESHOLD, DEFAULT_MUSIC_DB, SFX_KINDS,
};
use serde_json::Value;

fn text(value: &Value) -> &str {
    value.as_str().expect("string")
}

fn slashes(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// Thư mục tạm có đúng các file giả mà script sinh golden đã dùng.
fn fixture(golden: &Value) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_mix_golden_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for sub in ["audio/sfx", "audio/bgm", "extra"] {
        fs::create_dir_all(dir.join(sub)).expect("mkdir");
    }
    for name in golden["sfx_files"].as_array().expect("sfx_files") {
        fs::write(dir.join(format!("audio/sfx/{}.wav", text(name))), "x").expect("sfx");
    }
    for name in golden["music_files"].as_array().expect("music_files") {
        fs::write(dir.join("audio/bgm").join(text(name)), "x").expect("bgm");
    }
    fs::write(dir.join("audio/bgm/soft-pad.wav"), "x").expect("pad");
    fs::write(dir.join("extra/boom.wav"), "x").expect("boom");
    dir
}

#[test]
fn mix_args_match_python_golden() {
    let golden: Value =
        serde_json::from_str(include_str!("golden/mix_args.json")).expect("golden json");
    let dir = fixture(&golden);
    let root = slashes(&dir);
    let cases = golden["cases"].as_array().expect("cases");
    assert!(cases.len() >= 9);

    for case in cases {
        let name = text(&case["name"]);
        let video = text(&case["video"]);
        let seed = Path::new(video)
            .file_stem()
            .expect("stem")
            .to_string_lossy()
            .into_owned();
        let bgm = pick_music(
            &dir.join("audio/bgm"),
            case.get("mood").and_then(Value::as_str),
            &seed,
        )
        .expect("music");

        // File riêng trong golden là tương đối với thư mục tạm.
        let absolute = |events: &Value| {
            let raw = events
                .to_string()
                .replace("extra/", &format!("{root}/extra/"));
            serde_json::from_str::<Value>(&raw).expect("events")
        };
        let sfx = case
            .get("sfx")
            .map(|events| sfx_events(&absolute(events)))
            .unwrap_or_default()
            .into_iter()
            .map(|mut event| {
                if let SfxSource::Custom(path) = &mut event.source {
                    *path = path.replace(&format!("{root}/"), "");
                }
                event
            })
            .collect();
        let builtin = SFX_KINDS
            .into_iter()
            .filter(|kind| dir.join(format!("audio/sfx/{kind}.wav")).is_file())
            .map(|kind| (kind, format!("audio/sfx/{kind}.wav")))
            .collect();
        let number =
            |key: &str, default: f64| case.get(key).and_then(Value::as_f64).unwrap_or(default);

        let args = mix_args(&MixSpec {
            video: video.to_string(),
            bgm: slashes(&bgm).replace(&format!("{root}/"), ""),
            out: "out.mp4".to_string(),
            music_db: number("music_db", DEFAULT_MUSIC_DB),
            duck_ratio: number("duck_ratio", DEFAULT_DUCK_RATIO),
            duck_threshold: DEFAULT_DUCK_THRESHOLD,
            bgm_delay_s: number("bgm_delay_s", 0.0),
            chime: "audio/sfx/chime.wav".to_string(),
            chapters: case.get("markers").map(chapter_times).unwrap_or_default(),
            chalk: "audio/sfx/chalk.wav".to_string(),
            chalk_events: case.get("ink").map(chalk_events).unwrap_or_default(),
            builtin,
            sfx,
        });

        let expected: Vec<&str> = case["args"]
            .as_array()
            .expect("args")
            .iter()
            .map(text)
            .collect();
        assert_eq!(args, expected, "ca {name}");
    }
    let _ = fs::remove_dir_all(&dir);
}
