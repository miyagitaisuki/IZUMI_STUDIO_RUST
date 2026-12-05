//! Bất biến (proptest) của `layout_solver` (Chặng 4 · 4.3c PR 1):
//! - không panic: mọi đầu vào compare hoặc là `Ok`, hoặc là `Unsupported` (D-B);
//! - meta hợp lệ: `font_scale` luôn thuộc `FONT_SCALE_STEPS`;
//! - cắt cue liền nhau, không chồng lấn và không hở (khi không D-B).

use izumi_vislib::layout_solver::{allocate_cue_slices, LayoutSolver, FONT_SCALE_STEPS};
use izumi_vislib::{PyDict, PyValue, VislibError};
use proptest::prelude::*;

fn side(items: Vec<String>) -> PyValue {
    let mut d = PyDict::new();
    d.insert("title", PyValue::Str(String::new()));
    d.insert(
        "items",
        PyValue::List(items.into_iter().map(PyValue::Str).collect()),
    );
    PyValue::Dict(d)
}

fn compare_scene(
    cue: i64,
    until: i64,
    title: String,
    left: Vec<String>,
    right: Vec<String>,
) -> PyValue {
    let mut sc = PyDict::new();
    sc.insert("template", PyValue::Str("compare".to_owned()));
    sc.insert("cue", PyValue::Int(cue));
    sc.insert("until_cue", PyValue::Int(until));
    sc.insert("title", PyValue::Str(title));
    sc.insert("left", side(left));
    sc.insert("right", side(right));
    PyValue::Dict(sc)
}

fn layout_of(sc: &PyValue) -> &PyDict {
    match sc {
        PyValue::Dict(d) => match d.get("layout") {
            Some(PyValue::Dict(l)) => l,
            other => panic!("thiếu layout: {other:?}"),
        },
        other => panic!("cảnh không phải dict: {other:?}"),
    }
}

proptest! {
    #[test]
    fn compare_never_panics_and_scale_is_a_step(
        cue in 0i64..40,
        span in 0i64..12,
        title in "[a-zA-Z0-9 漢字かな]{0,30}",
        left in prop::collection::vec("[a-zA-Z0-9 漢字かな]{0,60}", 0..9),
        right in prop::collection::vec("[a-zA-Z0-9 漢字かな]{0,60}", 0..9),
        tall in any::<bool>(),
    ) {
        let aspect = if tall { "9:16" } else { "16:9" };
        let solver = LayoutSolver::new(aspect).expect("aspect hợp lệ");
        let scene = compare_scene(cue, cue + span, title, left, right);
        match solver.solve_scene(&scene) {
            Err(VislibError::Unsupported { .. }) => {}
            Err(other) => panic!("lỗi không mong đợi: {other}"),
            Ok(scenes) => {
                assert!(!scenes.is_empty());
                for sc in &scenes {
                    match layout_of(sc).get("font_scale") {
                        Some(PyValue::Float(fs)) => assert!(FONT_SCALE_STEPS.contains(fs), "font_scale {fs}"),
                        other => panic!("font_scale sai kiểu: {other:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn cue_slices_are_contiguous_without_overlap(
        cue in -3i64..40,
        until in -3i64..50,
        n in 0i64..8,
    ) {
        let total = (until - cue + 1).max(1);
        match allocate_cue_slices(cue, until, n) {
            // D-B: chỉ khi số phần vượt số cue
            Err(VislibError::Unsupported { .. }) => assert!(n > 1 && n > total),
            Err(other) => panic!("lỗi không mong đợi: {other}"),
            Ok(slices) if n <= 1 => assert_eq!(slices, vec![(cue, until)]),
            Ok(slices) => {
                assert_eq!(slices.len() as i64, n);
                assert_eq!(slices[0].0, cue);
                assert_eq!(slices.last().map(|s| s.1), Some(until));
                for &(a, b) in &slices {
                    assert!(a <= b, "đoạn rỗng {a}..{b}");
                }
                for w in slices.windows(2) {
                    assert_eq!(w[1].0, w[0].1 + 1, "hở hoặc chồng lấn: {w:?}");
                }
            }
        }
    }
}
