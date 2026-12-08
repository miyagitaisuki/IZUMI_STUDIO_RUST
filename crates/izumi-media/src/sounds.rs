//! Tổng hợp nhạc đệm và hiệu ứng cơ bản bằng bộ phát của ffmpeg (`lesson_audio.py make`).
//!
//! Không dùng mẫu thu âm nào nên không vướng bản quyền (CC0, xem `assets/audio/CREDITS.md`).
//! File `.wav` bị gitignore nên máy mới phải tự sinh.

use std::path::Path;

use crate::MediaError;

const CHORDS: [[&str; 3]; 4] = [
    ["261.63", "329.63", "392.0"],
    ["220.0", "261.63", "329.63"],
    ["174.61", "220.0", "261.63"],
    ["196.0", "246.94", "293.66"],
];

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(ToString::to_string).collect()
}

fn pad_args(out: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut filters = Vec::new();
    for (i, chord) in CHORDS.iter().enumerate() {
        for frequency in chord {
            let source = format!("sine=frequency={frequency}:sample_rate=44100");
            args.extend(owned(&["-f", "lavfi", "-t", "8.5", "-i", &source]));
        }
        let labels: String = (0..chord.len())
            .map(|k| format!("[{}:a]", i * chord.len() + k))
            .collect();
        filters.push(format!(
            "{labels}amix=inputs={}:normalize=0,afade=t=in:d=1.5,afade=t=out:st=7:d=1.5,volume=0.5[c{i}]",
            chord.len()
        ));
    }
    let chords: String = (0..CHORDS.len()).map(|i| format!("[c{i}]")).collect();
    filters.push(format!(
        "{chords}concat=n={}:v=0:a=1,lowpass=f=1800,tremolo=f=0.25:d=0.3,aecho=0.8:0.6:420:0.3,volume=5.2,alimiter=limit=0.8[out]",
        CHORDS.len()
    ));
    let graph = filters.join(";");
    args.extend(owned(&[
        "-filter_complex",
        &graph,
        "-map",
        "[out]",
        "-ar",
        "44100",
        "-ac",
        "2",
        out,
    ]));
    args
}

/// Hai nốt sin trộn lại (chuông chương, tiếng "ting").
fn bell_args(first: &str, second: &str, graph: &str, out: &str) -> Vec<String> {
    owned(&[
        "-f",
        "lavfi",
        "-i",
        first,
        "-f",
        "lavfi",
        "-i",
        second,
        "-filter_complex",
        graph,
        "-map",
        "[o]",
        "-ac",
        "2",
        out,
    ])
}

fn single_args(source: &str, filter: &str, out: &str) -> Vec<String> {
    owned(&["-f", "lavfi", "-i", source, "-af", filter, "-ac", "2", out])
}

/// Sinh lại `bgm/soft-pad.wav` và `sfx/{chime,whoosh,pop,click,ting}.wav` trong `audio_dir`.
///
/// # Errors
/// Không tạo được thư mục hoặc ffmpeg lỗi.
pub async fn make(audio_dir: &Path, timeout_ms: u64) -> Result<(), MediaError> {
    let pad = audio_dir.join("bgm").join("soft-pad.wav");
    let sfx = audio_dir.join("sfx");
    crate::create_parent(&pad).await?;
    crate::create_parent(&sfx.join("chime.wav")).await?;
    let path = |name: &str| sfx.join(name).display().to_string();

    let jobs = [
        pad_args(&pad.display().to_string()),
        bell_args(
            "sine=frequency=1046.5:sample_rate=44100:duration=0.9",
            "sine=frequency=1318.5:sample_rate=44100:duration=0.9",
            "[0:a][1:a]amix=inputs=2:normalize=0,afade=t=in:d=0.01,afade=t=out:st=0.05:d=0.85,volume=0.5[o]",
            &path("chime.wav"),
        ),
        single_args(
            "anoisesrc=d=0.6:c=pink:r=44100:a=0.5",
            "highpass=f=400,lowpass=f=5000,afade=t=in:d=0.25,afade=t=out:st=0.25:d=0.35,volume=0.4",
            &path("whoosh.wav"),
        ),
        single_args(
            "sine=frequency=520:sample_rate=44100:duration=0.11",
            "afade=t=in:d=0.008,afade=t=out:st=0.02:d=0.09,volume=0.35",
            &path("pop.wav"),
        ),
        single_args(
            "sine=frequency=1400:sample_rate=44100:duration=0.045",
            "afade=t=in:d=0.003,afade=t=out:st=0.008:d=0.037,volume=0.28",
            &path("click.wav"),
        ),
        bell_args(
            "sine=frequency=1568:sample_rate=44100:duration=0.5",
            "sine=frequency=2093:sample_rate=44100:duration=0.6",
            "[1:a]adelay=90|90[b];[0:a][b]amix=inputs=2:normalize=0,afade=t=in:d=0.005,afade=t=out:st=0.08:d=0.5,volume=0.4[o]",
            &path("ting.wav"),
        ),
    ];
    for args in jobs {
        crate::run_ffmpeg(&crate::ffmpeg_program(), args, timeout_ms).await?;
    }
    Ok(())
}
