//! Parity tests for Chặng 6.4 (`hub/tests/test_p3.py` — 9/9 cases + Rust edge cases).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use izumi_hub::lessons::{self, ArchiveManifest, LessonError, RelocateFileRow, RelocateTableRow};
use izumi_hub::registry::Registry;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "izumi_hub_lessons_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_group_workspace(label: &str) -> (TempDir, Registry) {
    let tmp = TempDir::new(label);
    for name in ["OPENCUT", "imeji", "textts", "demix"] {
        fs::create_dir_all(tmp.path().join(name)).expect("create repo dir");
    }
    let reg = Registry::from_value(
        json!({ "workspace": tmp.path().to_string_lossy() }),
        tmp.path().join("imeji_izumi"),
    )
    .expect("build registry");
    (tmp, reg)
}

fn write_aged_file(path: &Path, size: usize, age_days: u64) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, vec![b'x'; size]).expect("write bytes");
    if age_days > 0 {
        let target_time = SystemTime::now() - Duration::from_secs(age_days * 86_400);
        let file = File::options().write(true).open(path).expect("open file");
        file.set_modified(target_time).expect("set mtime");
    }
}

fn make_lessons_fixture(label: &str) -> (TempDir, PathBuf, PathBuf) {
    let tmp = TempDir::new(label);
    let root = tmp.path().join("lessons");
    let dest = tmp.path().join("kho");

    let old = root.join("bai-cu");
    write_aged_file(&old.join("bai-cu.final.mp4"), 10, 30);
    write_aged_file(&old.join("bai-cu.short.final.mp4"), 5, 30);
    write_aged_file(&old.join("bai-cu.mp4"), 100, 0);
    write_aged_file(&old.join("bai-cu.intro.mp4"), 20, 0);
    write_aged_file(&old.join("bai-cu.visuals.json"), 3, 0);
    write_aged_file(&old.join("bai-cu.thumb.png"), 4, 0);
    write_aged_file(&old.join("textts").join("L001.wav"), 7, 0);
    write_aged_file(&old.join("_preview").join("01.png"), 8, 0);
    write_aged_file(&old.join("preview_chalk").join("a.png"), 9, 0);

    let new = root.join("bai-moi");
    write_aged_file(&new.join("bai-moi.final.mp4"), 10, 1);
    write_aged_file(&new.join("bai-moi.mp4"), 50, 0);

    write_aged_file(&root.join("chua-xong").join("chua-xong.mp4"), 40, 0);
    write_aged_file(&root.join("_engine").join("x.mp4"), 1, 0);

    (tmp, root, dest)
}

#[test]
fn test_imeji_group() {
    let (_tmp, reg) = make_group_workspace("imeji_group");
    assert_eq!(
        reg.with_group(&["imeji_v2"]).expect("with_group"),
        vec!["imeji_v2"]
    );
    assert!(!reg.get("imeji").expect("imeji").enabled);
    assert_eq!(
        reg.with_group(&["textts"]).expect("with_group"),
        vec!["textts"]
    );
}

#[test]
fn test_group_member_disabled_is_skipped() {
    let (tmp, reg) = make_group_workspace("group_disabled");
    let reg_both = Registry::from_value(
        json!({
            "workspace": tmp.path().to_string_lossy(),
            "services": { "imeji": { "enabled": true } }
        }),
        reg.hub_root().to_path_buf(),
    )
    .expect("reg_both");
    assert_eq!(
        reg_both.with_group(&["imeji"]).expect("with_group"),
        vec!["imeji", "imeji_v2"]
    );
    assert_eq!(
        reg_both.with_group(&["imeji_v2"]).expect("with_group"),
        vec!["imeji_v2", "imeji"]
    );

    let reg_v1 = Registry::from_value(
        json!({
            "workspace": tmp.path().to_string_lossy(),
            "services": {
                "imeji": { "enabled": true },
                "imeji_v2": { "enabled": false }
            }
        }),
        reg.hub_root().to_path_buf(),
    )
    .expect("reg_v1");
    assert_eq!(
        reg_v1.with_group(&["imeji"]).expect("with_group"),
        vec!["imeji"]
    );
}

#[test]
fn test_lesson_jobs_needs_imeji_v2() {
    let (_tmp, reg) = make_group_workspace("lesson_jobs_dep");
    let order: Vec<&str> = reg
        .start_order(&["lesson_jobs"])
        .expect("start_order")
        .into_iter()
        .map(|s| s.name.as_str())
        .collect();
    let imeji_pos = order
        .iter()
        .position(|&name| name == "imeji_v2")
        .expect("imeji_v2 in order");
    let jobs_pos = order
        .iter()
        .position(|&name| name == "lesson_jobs")
        .expect("lesson_jobs in order");
    assert!(imeji_pos < jobs_pos);
}

#[test]
fn test_plan() {
    let (_tmp, root, _dest) = make_lessons_fixture("plan");
    let rows: BTreeMap<String, _> = lessons::plan(&root, 14.0)
        .expect("plan")
        .into_iter()
        .map(|r| (r.lesson.clone(), r))
        .collect();

    assert!(!rows.contains_key("_engine"));
    let old = rows.get("bai-cu").expect("bai-cu");
    assert!(old.eligible);
    let movable: BTreeSet<&str> = old.movable.iter().map(String::as_str).collect();
    let expected: BTreeSet<&str> = [
        "bai-cu.mp4",
        "bai-cu.intro.mp4",
        "_preview",
        "preview_chalk",
    ]
    .into_iter()
    .collect();
    assert_eq!(movable, expected);
    assert_eq!(old.movable_bytes, 137);
    assert!(!rows.get("bai-moi").expect("bai-moi").eligible);
    assert!(!rows.get("chua-xong").expect("chua-xong").eligible);
}

#[test]
fn test_dry_run_moves_nothing() {
    let (_tmp, root, dest) = make_lessons_fixture("dry_run");
    let rows = lessons::archive(&root, &dest, 14.0, None, false).expect("dry archive");
    let names: Vec<&str> = rows.iter().map(|r| r.lesson.as_str()).collect();
    assert_eq!(names, vec!["bai-cu"]);
    assert!(root.join("bai-cu").join("bai-cu.mp4").is_file());
    assert!(!dest.exists());
}

#[test]
fn test_archive_and_restore() {
    let (_tmp, root, dest) = make_lessons_fixture("archive_restore");
    lessons::archive(&root, &dest, 14.0, None, true).expect("apply archive");

    let cu = root.join("bai-cu");
    for keep in [
        "bai-cu.final.mp4",
        "bai-cu.short.final.mp4",
        "bai-cu.visuals.json",
        "bai-cu.thumb.png",
        "textts/L001.wav",
    ] {
        assert!(cu.join(keep).is_file(), "expected kept file: {keep}");
    }
    assert!(!cu.join("bai-cu.mp4").exists());
    assert!(dest
        .join("bai-cu")
        .join("_preview")
        .join("01.png")
        .is_file());

    let manifest: ArchiveManifest = serde_json::from_str(
        &fs::read_to_string(dest.join("archive.json")).expect("read manifest"),
    )
    .expect("parse manifest");
    assert!(manifest.lessons.contains_key("bai-cu"));
    assert!(root.join("bai-moi").join("bai-moi.mp4").is_file());

    let dry = lessons::restore(&dest, "bai-cu", false).expect("dry restore");
    assert!(!cu.join("bai-cu.mp4").exists());
    assert_eq!(dry.would_restore.as_ref().map(Vec::len), Some(4));

    lessons::restore(&dest, "bai-cu", true).expect("apply restore");
    assert_eq!(
        fs::metadata(cu.join("bai-cu.mp4"))
            .expect("stat restored")
            .len(),
        100
    );
    assert!(cu.join("preview_chalk").join("a.png").is_file());

    let manifest_after: ArchiveManifest = serde_json::from_str(
        &fs::read_to_string(dest.join("archive.json")).expect("read manifest after"),
    )
    .expect("parse manifest after");
    assert!(!manifest_after.lessons.contains_key("bai-cu"));
}

#[test]
fn test_relocate() {
    let (tmp, root, _dest) = make_lessons_fixture("relocate");
    let file = root.join("bai-cu").join("bai-cu.project.json");
    let payload = json!({
        "path": r"D:\AI\OPENCUT\lessons\bai-cu\a.wav",
        "web": "d:/ai/opencut/x.png",
        "khac": r"D:\AI\OPENCUT_cu\y",
        "goc": r"D:\AI\OPENCUT"
    });
    fs::write(&file, serde_json::to_string(&payload).expect("json")).expect("write project");

    let backup = tmp.path().join("bk");
    let dry = lessons::relocate(
        &root,
        r"D:\AI\OPENCUT",
        r"E:\Studio\apps\opencut",
        Some(&backup),
        false,
    )
    .expect("dry relocate");
    assert_eq!(
        dry,
        vec![RelocateFileRow {
            file: "bai-cu/bai-cu.project.json".to_string(),
            replacements: 3,
        }]
    );
    assert!(fs::read_to_string(&file)
        .expect("read before apply")
        .contains(r"OPENCUT\\lessons"));

    lessons::relocate(
        &root,
        r"D:\AI\OPENCUT",
        r"E:\Studio\apps\opencut",
        Some(&backup),
        true,
    )
    .expect("apply relocate");

    let data: Value =
        serde_json::from_str(&fs::read_to_string(&file).expect("read after")).expect("parse");
    assert_eq!(
        data["path"],
        json!(r"E:\Studio\apps\opencut\lessons\bai-cu\a.wav")
    );
    assert_eq!(data["web"], json!("E:/Studio/apps/opencut/x.png"));
    assert_eq!(data["khac"], json!(r"D:\AI\OPENCUT_cu\y"));
    assert_eq!(data["goc"], json!(r"E:\Studio\apps\opencut"));
    assert!(
        fs::read_to_string(backup.join("bai-cu").join("bai-cu.project.json"))
            .expect("read backup")
            .contains("OPENCUT")
    );
}

#[test]
fn test_relocate_sqlite() {
    let tmp = TempDir::new("relocate_sqlite");
    let db = tmp.path().join("opencut.db");
    {
        let conn = Connection::open(&db).expect("open db");
        conn.execute(
            "CREATE TABLE jobs (id TEXT, spec TEXT, path TEXT, n INTEGER)",
            [],
        )
        .expect("create table");
        let spec = serde_json::to_string(&json!({
            "project": r"D:\AI\OPENCUT\lessons\a\a.project.json",
            "w": "D:/AI/OPENCUT/x"
        }))
        .expect("spec json");
        conn.execute(
            "INSERT INTO jobs VALUES ('j1', ?1, ?2, 1)",
            params![spec, r"D:\AI\OPENCUT\lessons\a.mp4"],
        )
        .expect("insert j1");
        conn.execute(
            "INSERT INTO jobs VALUES ('j2', ?1, ?2, 2)",
            params!["{}", r"D:\AI\OPENCUT_cu\b"],
        )
        .expect("insert j2");
    }

    let dry = lessons::relocate_sqlite(&db, r"D:\AI\OPENCUT", r"E:\S\opencut", None, false)
        .expect("dry sqlite");
    assert_eq!(
        dry,
        vec![RelocateTableRow {
            table: "jobs".to_string(),
            replacements: 3,
        }]
    );

    let bk = tmp.path().join("bk");
    lessons::relocate_sqlite(&db, r"D:\AI\OPENCUT", r"E:\S\opencut", Some(&bk), true)
        .expect("apply sqlite");

    let conn = Connection::open(&db).expect("reopen db");
    let (spec2, path2): (String, String) = conn
        .query_row("SELECT spec, path FROM jobs WHERE id = 'j1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .expect("select j1");
    let path3: String = conn
        .query_row("SELECT path FROM jobs WHERE id = 'j2'", [], |r| r.get(0))
        .expect("select j2");

    let parsed_spec: Value = serde_json::from_str(&spec2).expect("parse spec2");
    assert_eq!(
        parsed_spec,
        json!({
            "project": r"E:\S\opencut\lessons\a\a.project.json",
            "w": "E:/S/opencut/x"
        })
    );
    assert_eq!(path2, r"E:\S\opencut\lessons\a.mp4");
    assert_eq!(path3, r"D:\AI\OPENCUT_cu\b");
    assert!(bk.join("opencut.db").is_file());
}

#[test]
fn test_archive_inside_lessons_is_refused() {
    let (_tmp, root, _dest) = make_lessons_fixture("inside_refused");
    let err = lessons::archive(&root, &root.join("kho"), 14.0, None, true)
        .expect_err("archive inside lessons must fail");
    assert!(matches!(err, LessonError::ArchiveInsideLessons { .. }));

    let same_err = lessons::archive(&root, &root, 14.0, None, false)
        .expect_err("archive onto lessons root must fail");
    assert!(matches!(same_err, LessonError::ArchiveInsideLessons { .. }));
}

#[test]
fn test_relocate_handles_empty_root_and_unicode_safely() {
    let (_tmp, root, _dest) = make_lessons_fixture("relocate_edge");
    let file = root.join("bai-cu").join("unicode.json");
    fs::write(
        &file,
        serde_json::to_string(&json!({
            "title": "Tiếng Việt — 日本語",
            "path": r"D:\AI\OPENCUT\lessons\bài-1\a.wav"
        }))
        .expect("json"),
    )
    .expect("write unicode json");

    let noop = lessons::relocate(&root, "", r"E:\New", None, false).expect("empty root noop");
    assert!(noop.is_empty());

    let res = lessons::relocate(&root, r"D:\AI\OPENCUT", r"E:\Studio", None, true)
        .expect("unicode relocate");
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].replacements, 1);
    let data: Value =
        serde_json::from_str(&fs::read_to_string(&file).expect("read")).expect("parse");
    assert_eq!(data["title"], json!("Tiếng Việt — 日本語"));
    assert_eq!(data["path"], json!(r"E:\Studio\lessons\bài-1\a.wav"));
}

#[test]
fn test_relocate_sqlite_skips_without_rowid_table() {
    let tmp = TempDir::new("relocate_without_rowid");
    let db = tmp.path().join("mixed.db");
    {
        let conn = Connection::open(&db).expect("open db");
        conn.execute(
            "CREATE TABLE kv (k TEXT PRIMARY KEY, v TEXT) WITHOUT ROWID",
            [],
        )
        .expect("create without rowid table");
        conn.execute("INSERT INTO kv VALUES ('a', 'b')", [])
            .expect("insert kv");
        conn.execute("CREATE TABLE jobs (id TEXT, path TEXT)", [])
            .expect("create jobs");
        conn.execute(
            "INSERT INTO jobs VALUES ('j1', ?1)",
            params![r"D:\AI\OPENCUT\lessons\a.mp4"],
        )
        .expect("insert job");
    }

    let res = lessons::relocate_sqlite(&db, r"D:\AI\OPENCUT", r"E:\S\opencut", None, true)
        .expect("relocate mixed db");
    assert_eq!(
        res,
        vec![RelocateTableRow {
            table: "jobs".to_string(),
            replacements: 1,
        }]
    );
}
