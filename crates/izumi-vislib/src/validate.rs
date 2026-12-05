//! Luật kiểm `visuals.json`, mirror `apps/opencut/apps/intro/src/lesson/validate.ts` (Chặng 4 · 4.1, quyết định Q2).
//!
//! Hợp đồng bất đối xứng đi lên: mọi LỖI do đây sinh ra phải nằm trong tập lỗi của `validate.ts`
//! với đúng cùng thông điệp (kiểm bằng golden). Cảnh báo và khóa lạ là phần Rust bổ sung.
//!
//! Chưa port (cần ngữ cảnh ngoài file, xem [`SKIPPED_RULES`]): cue theo SRT, accent theo thư mục lottie,
//! file ảnh/sprite, nội dung `ink` (line_cut), độ dài chữ Việt và kiểm tiếng Nhật ngoài 「」.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

use crate::schema::{
    ChartItem, CompareSide, DocChoiceBox, DocumentSpec, EmailBodyLine, EmailWindow, Scene,
    SceneLayoutMeta, Timing, VisualsFile, VnBoard,
};

pub const TONES: [&str; 5] = ["pink", "navy", "mint", "sun", "sky"];
pub const ASPECTS: [&str; 2] = ["16:9", "9:16"];
pub const SFX_KINDS: [&str; 11] = [
    "whoosh",
    "pop",
    "ting",
    "click",
    "chalk",
    "camera_shutter",
    "sub_bass_drop",
    "ui_window_snap",
    "anime_speed_whoosh",
    "ethereal_swell",
    "impact_flash_hit",
];
pub const OVERLAY_KINDS: [&str; 18] = [
    "dust_particles",
    "progress_pill",
    "cinema_letterbox",
    "white_flash",
    "god_ray",
    "luminous_ribbon",
    "speedlines",
    "impact_flash",
    "camera_viewfinder",
    "magical_transition",
    "grid_notebook",
    "washi_paper",
    "next_stop_hud",
    "line_badge",
    "shutter_flash",
    "eye_blink_reveal",
    "chromatic_pulse",
    "striped_iris_wipe",
];

/// Luật `validate.ts` mà đợt 1 chưa port (cần ngữ cảnh ngoài file).
pub const SKIPPED_RULES: [&str; 5] = [
    "cue trong 0..số cue của SRT",
    "accent có file trong public/lottie",
    "file ảnh/sprite/background tồn tại",
    "nội dung ink (validateInk của line_cut)",
    "độ dài chữ và kiểm tiếng Nhật ngoài 「」",
];

const TIMING_KEYS: [&str; 16] = [
    "cue",
    "until_cue",
    "accent",
    "accent_at",
    "accent_duration",
    "accent_pos",
    "background",
    "sprite",
    "lineSprites",
    "listenerSprite",
    "tone",
    "hide_sprite",
    "anchor",
    "overlay",
    "sfx",
    "ink",
];

/// Khóa riêng của từng template (ngoài `template` và `TIMING_KEYS`).
fn template_keys(template: &str) -> &'static [&'static str] {
    match template {
        "title" => &["title", "subtitle", "badge", "layout"],
        "grammar" => &["title", "parts", "join", "result", "note", "layout"],
        "compare" => &["title", "left", "right", "layout"],
        "chart" => &["title", "kind", "items", "highlight", "unit", "layout"],
        "dialogue" => &["title", "lines", "layout", "layout_meta"],
        "email" => &[
            "title",
            "windowTitle",
            "to",
            "cc",
            "subject",
            "body",
            "focus",
            "badges",
            "signature",
            "callout",
            "attachment",
            "layout",
        ],
        "image" => &["title", "images", "note", "layout"],
        "practice" => &[
            "title", "question", "options", "answer", "think", "explain", "delay", "layout",
        ],
        "examples" => &["title", "items", "note"],
        "vn" => &["lines", "board", "choice", "layout"],
        "custom_scene" => &[
            "id",
            "kind",
            "lesson_id",
            "custom_component",
            "custom_props",
            "caption_safe",
            "allow_static",
            "layout",
        ],
        _ => &[],
    }
}

/// Kết quả kiểm một file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Khóa không có trong schema. Không phải lỗi parse; `--strict` coi là lỗi.
    pub unknown_keys: Vec<String>,
}

/// Kiểm một file đã parse. `raw` là cùng nội dung ở dạng `Value`, dùng để tìm khóa lạ.
pub fn validate(file: &VisualsFile, raw: &Value) -> Report {
    let mut r = Report::default();
    if let Some(aspect) = file.aspect.as_deref() {
        if !ASPECTS.contains(&aspect) {
            r.errors.push(format!(
                "aspect must be one of {} (got {})",
                ASPECTS.join(", "),
                json_string(aspect)
            ));
        }
    }
    if file.scenes.is_empty() {
        r.warnings
            .push("no scenes: every sentence gets a keyword scene".to_string());
    }

    let raw_scenes = raw.get("scenes").and_then(Value::as_array);
    let mut seen_cues: BTreeSet<i32> = BTreeSet::new();
    for (n, scene) in file.scenes.iter().enumerate() {
        let here = format!("scenes[{n}] ({})", scene.template());
        let timing = scene.timing();

        if !seen_cues.insert(timing.cue) {
            r.warnings.push(format!(
                "{here}: another scene already starts at cue {}",
                timing.cue
            ));
        }
        if timing.until_cue.is_some_and(|until| until < timing.cue) {
            r.errors
                .push(format!("{here}: until_cue must be an integer >= cue"));
        }
        check_tone(timing.tone.as_deref(), "scene", &here, &mut r.errors);
        check_overlay_and_sfx(timing, &here, &mut r.errors);
        if let Some(layout) = scene.layout() {
            check_layout(layout, &here, &mut r.errors);
        }
        check_scene(scene, &here, &mut r.errors);

        if let Some(raw_scene) = raw_scenes.and_then(|list| list.get(n)) {
            for key in unknown_scene_keys(raw_scene, scene.template()) {
                r.unknown_keys.push(format!(
                    "{here}: khóa \"{key}\" không có trong schema vislib"
                ));
            }
        }
    }
    r
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn is_text(s: Option<&str>) -> bool {
    s.is_some_and(|v| !v.trim().is_empty())
}

fn check_tone(tone: Option<&str>, where_: &str, here: &str, errors: &mut Vec<String>) {
    if let Some(t) = tone {
        if !TONES.contains(&t) {
            errors.push(format!(
                "{here}: {where_} tone must be one of {}",
                TONES.join(", ")
            ));
        }
    }
}

fn check_overlay_and_sfx(timing: &Timing, here: &str, errors: &mut Vec<String>) {
    if let Some(overlay) = &timing.overlay {
        if !overlay
            .kind
            .as_deref()
            .is_some_and(|k| OVERLAY_KINDS.contains(&k))
        {
            errors.push(format!(
                "{here}: overlay.kind must be one of {}",
                OVERLAY_KINDS.join(", ")
            ));
        }
    }
    for (si, ev) in timing.sfx.iter().flatten().enumerate() {
        if !ev.kind.as_deref().is_some_and(|k| SFX_KINDS.contains(&k)) {
            errors.push(format!(
                "{here}: sfx[{si}].kind must be one of {}",
                SFX_KINDS.join(", ")
            ));
        } else if ev.at_s.is_some_and(|s| s < 0.0) {
            errors.push(format!("{here}: sfx[{si}].at_s must be a number >= 0"));
        }
    }
}

fn check_layout(layout: &SceneLayoutMeta, here: &str, errors: &mut Vec<String>) {
    if let Some(aspect) = layout.aspect.as_deref() {
        if !ASPECTS.contains(&aspect) {
            errors.push(format!(
                "{here}: layout.aspect must be one of {}",
                ASPECTS.join(", ")
            ));
        }
    }
    if let Some(scale) = layout.font_scale {
        if !(0.5..=1.2).contains(&scale) {
            errors.push(format!(
                "{here}: layout.font_scale must be between 0.5 and 1.2"
            ));
        }
    }
}

fn check_scene(scene: &Scene, here: &str, errors: &mut Vec<String>) {
    match scene {
        Scene::Title(s) => {
            if !is_text(s.title.as_deref()) {
                errors.push(format!("{here}: title is required"));
            }
        }
        Scene::Grammar(s) => check_grammar(
            s.parts.as_deref(),
            s.join.as_deref(),
            s.result.as_ref().map(|res| res.text.as_deref()),
            here,
            errors,
        ),
        Scene::Compare(s) => {
            check_compare_side("left", s.left.as_ref(), here, errors);
            check_compare_side("right", s.right.as_ref(), here, errors);
        }
        Scene::Chart(s) => check_chart(
            s.kind.as_deref(),
            s.items.as_deref(),
            s.highlight,
            here,
            errors,
        ),
        Scene::Dialogue(s) => {
            match s.lines.as_deref() {
                Some(lines) if !lines.is_empty() => {
                    for (i, line) in lines.iter().enumerate() {
                        if !is_text(line.text.as_deref()) {
                            errors.push(format!("{here}: lines[{i}].text is required"));
                        }
                    }
                }
                _ => errors.push(format!("{here}: lines is required")),
            }
            if let Some(layout) = s.layout.as_deref() {
                if layout != "bubbles" && layout != "timeline" {
                    errors.push(format!(
                        "{here}: layout must be \"bubbles\" or \"timeline\""
                    ));
                }
            }
        }
        Scene::Email(s) => {
            check_email_body(&s.window, here, errors);
            if let Some(sig) = s.window.signature.as_deref() {
                if sig.is_empty() || !sig.iter().all(|line| is_text(Some(line))) {
                    errors.push(format!(
                        "{here}: signature must be a list of non-empty strings"
                    ));
                }
            }
        }
        Scene::Image(s) => match s.images.as_deref() {
            Some(images) if (1..=3).contains(&images.len()) => {
                for (i, im) in images.iter().enumerate() {
                    if !is_text(im.src.as_deref()) {
                        errors.push(format!("{here}: images[{i}].src is required"));
                    }
                }
            }
            _ => errors.push(format!("{here}: images needs 1 to 3 entries")),
        },
        Scene::Practice(s) => {
            if !is_text(s.question.as_deref()) {
                errors.push(format!("{here}: question is required"));
            }
            if options_valid(s.options.as_deref()) {
                let len = s.options.as_deref().map_or(0, <[String]>::len);
                if !index_into(s.answer, len) {
                    errors.push(format!("{here}: answer must be an index into options"));
                }
            } else {
                errors.push(format!("{here}: options needs 2 to 4 non-empty strings"));
            }
            if s.think.is_some_and(|t| !(0.0..=30.0).contains(&t)) {
                errors.push(format!("{here}: think must be 0..30 seconds"));
            }
        }
        Scene::Examples(s) => match s.items.as_deref() {
            Some(items) if (1..=4).contains(&items.len()) => {
                for (i, it) in items.iter().enumerate() {
                    if !is_text(it.text.as_deref()) {
                        errors.push(format!("{here}: items[{i}].text is required"));
                    } else if it.cue.is_some_and(|c| c < scene.timing().cue) {
                        errors.push(format!(
                            "{here}: items[{i}].cue must be an integer >= the scene's cue"
                        ));
                    }
                }
            }
            _ => errors.push(format!("{here}: items needs 1 to 4 examples")),
        },
        Scene::Vn(s) => check_vn(s, here, errors),
        Scene::CustomScene(_) => {}
    }
}

fn check_grammar(
    parts: Option<&[crate::schema::GrammarPart]>,
    join: Option<&str>,
    result_text: Option<Option<&str>>,
    here: &str,
    errors: &mut Vec<String>,
) {
    match parts {
        Some(parts) if parts.len() >= 2 => {
            for (i, part) in parts.iter().enumerate() {
                if !is_text(part.text.as_deref()) {
                    errors.push(format!("{here}: parts[{i}].text is required"));
                } else {
                    check_tone(part.tone.as_deref(), &format!("parts[{i}]"), here, errors);
                }
            }
        }
        _ => errors.push(format!("{here}: parts needs at least 2 items")),
    }
    if let Some(text) = result_text {
        if !is_text(text) {
            errors.push(format!("{here}: result needs text"));
        }
    }
    if let Some(j) = join {
        if j != "+" && j != "→" {
            errors.push(format!("{here}: join must be \"+\" or \"→\""));
        }
    }
}

fn check_compare_side(
    side: &str,
    value: Option<&CompareSide>,
    here: &str,
    errors: &mut Vec<String>,
) {
    let Some(s) = value else {
        errors.push(format!("{here}: {side} needs a title and items"));
        return;
    };
    let has_items = s.items.as_deref().is_some_and(|items| !items.is_empty());
    if !is_text(s.title.as_deref()) || !has_items {
        errors.push(format!("{here}: {side} needs a title and items"));
        return;
    }
    check_tone(s.tone.as_deref(), side, here, errors);
    let all_text = s.items.iter().flatten().all(|item| is_text(Some(item)));
    if !all_text {
        errors.push(format!("{here}: {side}.items must be non-empty strings"));
    }
}

fn check_chart(
    kind: Option<&str>,
    items: Option<&[ChartItem]>,
    highlight: Option<i32>,
    here: &str,
    errors: &mut Vec<String>,
) {
    if kind != Some("bar") && kind != Some("donut") {
        errors.push(format!("{here}: kind must be \"bar\" or \"donut\""));
    }
    match items {
        Some(items) if items.len() >= 2 => {
            for (i, it) in items.iter().enumerate() {
                let valid = is_text(it.label.as_deref())
                    && it.value.is_some_and(|v| v.is_finite() && v >= 0.0);
                if !valid {
                    errors.push(format!(
                        "{here}: items[{i}] needs a label and a number value >= 0"
                    ));
                }
            }
            if let Some(h) = highlight {
                if h >= items.len() as i32 {
                    errors.push(format!("{here}: highlight must be an index into items"));
                }
            }
        }
        _ => errors.push(format!("{here}: items needs at least 2 entries")),
    }
}

fn options_valid(options: Option<&[String]>) -> bool {
    options.is_some_and(|o| (2..=4).contains(&o.len()) && o.iter().all(|s| is_text(Some(s))))
}

fn index_into(answer: Option<i32>, len: usize) -> bool {
    answer.is_some_and(|a| a >= 0 && (a as usize) < len)
}

fn check_email_body(window: &EmailWindow, here: &str, errors: &mut Vec<String>) {
    match window.body.as_deref() {
        Some(body) if !body.is_empty() => {
            for (i, line) in body.iter().enumerate() {
                match line {
                    EmailBodyLine::Text(text) => {
                        if !is_text(Some(text)) {
                            errors.push(format!("{here}: body[{i}] must be a non-empty string"));
                        }
                    }
                    EmailBodyLine::Line { text, tone, .. } => {
                        if !is_text(text.as_deref()) {
                            errors.push(format!("{here}: body[{i}].text is required"));
                        } else {
                            check_tone(tone.as_deref(), &format!("body[{i}]"), here, errors);
                        }
                    }
                }
            }
        }
        _ => errors.push(format!("{here}: body needs at least 1 line")),
    }
}

fn check_vn(scene: &crate::schema::VnScene, here: &str, errors: &mut Vec<String>) {
    let hide_sprite = scene.timing.hide_sprite == Some(true);
    let sprite = scene.timing.sprite.as_deref();
    if !hide_sprite {
        if !is_text(sprite) {
            errors.push(format!("{here}: sprite is required"));
        }
    } else if sprite.is_some() && !is_text(sprite) {
        errors.push(format!(
            "{here}: sprite not found: {}",
            sprite.unwrap_or_default()
        ));
    }

    let n_lines = scene.lines.as_deref().map_or(0, <[_]>::len);
    match scene.lines.as_deref() {
        Some(lines) if !lines.is_empty() => {
            for (i, line) in lines.iter().enumerate() {
                if !is_text(line.who.as_deref()) || !is_text(line.text.as_deref()) {
                    errors.push(format!("{here}: lines[{i}] needs who and text"));
                }
            }
        }
        _ => errors.push(format!("{here}: lines needs at least one line")),
    }

    if let Some(board) = &scene.board {
        check_vn_board(board, n_lines, here, errors);
    }
    if let Some(choice) = &scene.choice {
        if !is_text(choice.question.as_deref()) {
            errors.push(format!("{here}: choice.question is required"));
        } else if !options_valid(choice.options.as_deref()) {
            errors.push(format!("{here}: choice.options needs 2 to 4 strings"));
        } else {
            let len = choice.options.as_deref().map_or(0, <[String]>::len);
            if !index_into(choice.answer, len) {
                errors.push(format!(
                    "{here}: choice.answer must be an index into options"
                ));
            }
        }
    }
}

fn check_vn_board(board: &VnBoard, n_lines: usize, here: &str, errors: &mut Vec<String>) {
    // `nLines - 1` của validate.ts: với 0 dòng thông điệp in ra "-1".
    let last = n_lines as i64 - 1;
    let line_in_range = |at: Option<i32>| at.is_some_and(|a| a >= 0 && (a as i64) < n_lines as i64);

    if board.style.as_deref() == Some("cards") {
        for (i, row) in board.rows.iter().flatten().enumerate() {
            if row.at_line.is_some() && !line_in_range(row.at_line) {
                errors.push(format!(
                    "{here}: board.rows[{i}].atLine must index lines (0..{last})"
                ));
            }
        }
    }
    if let Some(document) = &board.document {
        check_document(document, n_lines, last, here, errors, &line_in_range);
    }
}

fn check_document(
    document: &DocumentSpec,
    _n_lines: usize,
    last: i64,
    here: &str,
    errors: &mut Vec<String>,
    line_in_range: &dyn Fn(Option<i32>) -> bool,
) {
    let lines = document.lines.as_deref().unwrap_or_default();
    if lines.is_empty() {
        errors.push(format!("{here}: board.document.lines is required"));
    }
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for id in lines.iter().filter_map(|l| l.id.as_deref()) {
        if !id.is_empty() {
            ids.insert(id);
        }
    }
    for box_ in [&document.stamps, &document.decision].into_iter().flatten() {
        insert_box_id(box_, &mut ids);
    }
    for (i, mark) in document.marks.iter().flatten().enumerate() {
        let target = mark.target.as_deref();
        if !target.is_some_and(|t| ids.contains(t)) {
            errors.push(format!(
                "{here}: board.document.marks[{i}].target \"{}\" is not a line/stamps/decision id",
                target.unwrap_or("undefined")
            ));
        }
        if !line_in_range(mark.at_line) {
            errors.push(format!(
                "{here}: board.document.marks[{i}].atLine must index lines (0..{last})"
            ));
        }
    }
}

fn insert_box_id<'a>(box_: &'a DocChoiceBox, ids: &mut BTreeSet<&'a str>) {
    if let Some(id) = box_.id.as_deref() {
        if !id.is_empty() {
            ids.insert(id);
        }
    }
}

fn unknown_scene_keys(raw_scene: &Value, template: &str) -> Vec<String> {
    let Some(obj) = raw_scene.as_object() else {
        return Vec::new();
    };
    let extra = template_keys(template);
    obj.keys()
        .filter(|k| {
            let k = k.as_str();
            k != "template" && !TIMING_KEYS.contains(&k) && !extra.contains(&k)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_visuals;

    fn run(text: &str) -> Report {
        let (file, raw) = parse_visuals(text).expect("fixture JSON phải parse");
        validate(&file, &raw)
    }

    #[test]
    fn empty_scenes_warns_and_has_no_errors() {
        let r = run(r#"{"scenes": []}"#);
        assert!(r.errors.is_empty());
        assert_eq!(
            r.warnings,
            vec!["no scenes: every sentence gets a keyword scene"]
        );
    }

    #[test]
    fn bad_aspect_is_reported_with_json_value() {
        let r = run(r#"{"aspect": "4:3", "scenes": []}"#);
        assert_eq!(
            r.errors,
            vec![r#"aspect must be one of 16:9, 9:16 (got "4:3")"#]
        );
    }

    #[test]
    fn until_cue_before_cue_is_error() {
        let r =
            run(r#"{"scenes": [{"template": "title", "cue": 3, "until_cue": 2, "title": "x"}]}"#);
        assert!(r
            .errors
            .contains(&"scenes[0] (title): until_cue must be an integer >= cue".to_string()));
    }

    #[test]
    fn grammar_needs_two_parts_and_valid_join() {
        let r = run(
            r#"{"scenes": [{"template": "grammar", "cue": 0, "parts": [{"text": "a"}], "join": "+"}]}"#,
        );
        assert_eq!(
            r.errors,
            vec!["scenes[0] (grammar): parts needs at least 2 items"]
        );
        let r = run(
            r#"{"scenes": [{"template": "grammar", "cue": 0, "parts": [{"text": "a"}], "join": "x"}]}"#,
        );
        assert_eq!(
            r.errors,
            vec![
                "scenes[0] (grammar): parts needs at least 2 items",
                r#"scenes[0] (grammar): join must be "+" or "→""#,
            ]
        );
        let r = run(
            r#"{"scenes": [{"template": "grammar", "cue": 0, "parts": [{"text": "a"}, {"text": "b"}], "join": "x"}]}"#,
        );
        assert_eq!(
            r.errors,
            vec![r#"scenes[0] (grammar): join must be "+" or "→""#]
        );
    }

    #[test]
    fn chart_highlight_is_index_into_items() {
        let good = r#"{"scenes": [{"template": "chart", "cue": 0, "kind": "bar", "highlight": 1,
            "items": [{"label": "a", "value": 1}, {"label": "b", "value": 2}]}]}"#;
        assert!(run(good).errors.is_empty());
        let bad = good.replace("\"highlight\": 1", "\"highlight\": 2");
        assert_eq!(
            run(&bad).errors,
            vec!["scenes[0] (chart): highlight must be an index into items"]
        );
    }

    #[test]
    fn vn_hidden_sprite_only_fails_when_present_but_blank() {
        let hidden = r#"{"scenes": [{"template": "vn", "cue": 0, "hide_sprite": true,
            "lines": [{"who": "a", "text": "b"}]}]}"#;
        assert!(run(hidden).errors.is_empty());
        let shown = hidden.replace("\"hide_sprite\": true", "\"hide_sprite\": false");
        assert_eq!(
            run(&shown).errors,
            vec!["scenes[0] (vn): sprite is required"]
        );
    }

    #[test]
    fn vn_board_marks_must_target_known_ids() {
        let text = r#"{"scenes": [{"template": "vn", "cue": 0, "sprite": "s.png",
            "lines": [{"who": "a", "text": "b"}],
            "board": {"document": {"lines": [{"id": "l1", "text": "t"}],
                "marks": [{"target": "nope", "atLine": 0}]}}}]}"#;
        assert_eq!(
            run(text).errors,
            vec![
                r#"scenes[0] (vn): board.document.marks[0].target "nope" is not a line/stamps/decision id"#
            ]
        );
    }

    #[test]
    fn unknown_key_is_warning_not_error() {
        let r =
            run(r#"{"scenes": [{"template": "title", "cue": 0, "title": "x", "surprise": 1}]}"#);
        assert!(r.errors.is_empty());
        assert_eq!(r.unknown_keys.len(), 1);
    }

    #[test]
    fn empty_and_single_element_lists_are_handled() {
        let r = run(r#"{"scenes": [{"template": "image", "cue": 0, "images": []}]}"#);
        assert_eq!(
            r.errors,
            vec!["scenes[0] (image): images needs 1 to 3 entries"]
        );
        let r =
            run(r#"{"scenes": [{"template": "image", "cue": 0, "images": [{"src": "a.png"}]}]}"#);
        assert!(r.errors.is_empty());
    }
}
