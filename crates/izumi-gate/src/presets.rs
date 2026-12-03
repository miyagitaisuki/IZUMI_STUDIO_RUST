use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::hash::strip_bom;

pub const DEFAULT_OVERLAY_PRESETS: &[&str] = &[
    // 13 baseline presets
    "camera_viewfinder",
    "cinema_letterbox",
    "dust_particles",
    "god_ray",
    "grid_notebook",
    "impact_flash",
    "line_badge",
    "luminous_ribbon",
    "magical_transition",
    "next_stop_hud",
    "speedlines",
    "washi_paper",
    "white_flash",
    // 4 Phase 5C presets
    "shutter_flash",
    "eye_blink_reveal",
    "chromatic_pulse",
    "striped_iris_wipe",
];

pub fn default_overlay_set() -> HashSet<String> {
    DEFAULT_OVERLAY_PRESETS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

pub fn load_overlay_presets(custom_path: Option<&Path>) -> Result<HashSet<String>, String> {
    let Some(path) = custom_path else {
        return Ok(default_overlay_set());
    };

    let raw = fs::read_to_string(path)
        .map_err(|err| format!("Failed to read presets file {}: {err}", path.display()))?;
    let clean = strip_bom(&raw);

    if let Ok(list) = serde_json::from_str::<Vec<String>>(clean) {
        return Ok(list.into_iter().collect());
    }

    let items: HashSet<String> = clean
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(ToString::to_string)
        .collect();

    if items.is_empty() {
        return Err(format!(
            "Presets file {} contained no valid preset names",
            path.display()
        ));
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_presets_contains_all_17_entries() {
        let set = default_overlay_set();
        assert_eq!(set.len(), 17);
        assert!(set.contains("camera_viewfinder"));
        assert!(set.contains("striped_iris_wipe"));
        assert!(!set.contains("non_existent_overlay"));
    }
}
