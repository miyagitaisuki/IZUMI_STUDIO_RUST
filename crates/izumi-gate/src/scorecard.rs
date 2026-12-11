//! Multi-modal anti-shortcut checks, asset contract verification, and transparent Scorecards.
//!
//! Pure offline leaf logic inside `izumi-gate`: verifies all 4 production asset layers
//! (Blender 3D, AI images, illustrations, audio/SFX), catches dropped Director commitments
//! (`CODER_ASSET_CONTRACT_DROPPED`), and evaluates weighted 0–100 Scorecards with fail floors.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::rubric::{RubricMode, RubricProfile};

/// Observed multi-modal asset inventory for a lesson or video project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AssetInventory {
    pub duration_secs: u64,
    pub total_scenes: usize,
    pub illustrated_scenes: usize,
    pub blender_shots: usize,
    pub ai_images_generated: usize,
    /// Total image references placed across scenes.
    pub total_image_refs: usize,
    /// Count of distinct unique images referenced across scenes.
    pub unique_image_refs: usize,
    pub sfx_cues: usize,
    pub has_bgm_mood: bool,
    /// Explicit human exemption in `project.yaml` (`blender_exempt: true`).
    pub blender_exempt: bool,
}

impl AssetInventory {
    /// Computes the fraction of image references that reuse an already-used image (`0.0..=1.0`).
    #[must_use]
    pub fn image_reuse_ratio(&self) -> f64 {
        if self.total_image_refs == 0 {
            return 0.0;
        }
        let reused = self.total_image_refs.saturating_sub(self.unique_image_refs);
        ((reused as f64) / (self.total_image_refs as f64)).clamp(0.0, 1.0)
    }

    /// Computes the fraction of scenes containing visual media (`0.0..=1.0`).
    #[must_use]
    pub fn illustrated_scene_ratio(&self) -> f64 {
        if self.total_scenes == 0 {
            return 0.0;
        }
        ((self.illustrated_scenes as f64) / (self.total_scenes as f64)).clamp(0.0, 1.0)
    }
}

/// Asset commitment locked at Director stage (`storyboard.json` + `.approved_hash`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetContract {
    #[serde(default)]
    pub blender_shots: Vec<String>,
    #[serde(default)]
    pub ai_images: Vec<String>,
    #[serde(default)]
    pub illustrations: Vec<String>,
    #[serde(default)]
    pub sfx_cues: Vec<String>,
}

/// Violation emitted when a project falls below its rubric's `[media_richness_budget]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetViolation {
    pub code: String,
    pub detail: String,
}

/// Violation emitted when Coder silently drops an asset committed by Director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractDrop {
    pub code: String,
    pub kind: String,
    pub asset_id: String,
    pub detail: String,
}

/// Evaluated score for a single rubric pillar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PillarScore {
    pub name: String,
    pub score: u32,
    pub weight: u32,
    pub min_score: u32,
    pub below_floor: bool,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Final gate verdict for a [`Scorecard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ScoreVerdict {
    Pass,
    Advisory,
    Fail,
}

/// Transparent public Scorecard emitted by the hidden quality gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scorecard {
    pub profile: String,
    pub rubric_version: String,
    pub mode: RubricMode,
    pub verdict: ScoreVerdict,
    pub total_score: u32,
    pub min_total_score: u32,
    pub technical_passed: bool,
    pub pillars: Vec<PillarScore>,
    pub budget_violations: Vec<BudgetViolation>,
    pub contract_drops: Vec<ContractDrop>,
}

/// Checks an [`AssetInventory`] against the rubric's 4-layer `[media_richness_budget]`.
#[must_use]
pub fn evaluate_media_budget(rubric: &RubricProfile, inv: &AssetInventory) -> Vec<BudgetViolation> {
    let b = &rubric.media_richness_budget;
    let mut out = Vec::new();

    if inv.unique_image_refs > inv.total_image_refs {
        out.push(BudgetViolation {
            code: "MEDIA_INVENTORY_INCONSISTENT".to_string(),
            detail: format!(
                "dữ liệu inventory bất nhất: unique_image_refs ({}) > total_image_refs ({})",
                inv.unique_image_refs, inv.total_image_refs
            ),
        });
    }
    if inv.illustrated_scenes > inv.total_scenes {
        out.push(BudgetViolation {
            code: "MEDIA_INVENTORY_INCONSISTENT".to_string(),
            detail: format!(
                "dữ liệu inventory bất nhất: illustrated_scenes ({}) > total_scenes ({})",
                inv.illustrated_scenes, inv.total_scenes
            ),
        });
    }

    let long_enough = inv.duration_secs >= b.min_duration_secs_for_budget;

    if long_enough
        && b.min_blender_shots > 0
        && !(inv.blender_exempt && b.allow_exempt_override)
        && inv.blender_shots < b.min_blender_shots
    {
        out.push(BudgetViolation {
            code: "MEDIA_BLENDER_UNDER_BUDGET".to_string(),
            detail: format!(
                "cần tối thiểu {} cảnh Blender 3D, hiện chỉ có {}",
                b.min_blender_shots, inv.blender_shots
            ),
        });
    }

    if long_enough && b.min_ai_images > 0 && inv.ai_images_generated < b.min_ai_images {
        out.push(BudgetViolation {
            code: "MEDIA_AI_IMAGE_UNDER_BUDGET".to_string(),
            detail: format!(
                "cần tối thiểu {} ảnh AI sinh mới (imeji_v2), hiện chỉ có {}",
                b.min_ai_images, inv.ai_images_generated
            ),
        });
    }

    let reuse = inv.image_reuse_ratio();
    if inv.total_image_refs > 0 && reuse > b.max_image_reuse_ratio + 1e-9 {
        out.push(BudgetViolation {
            code: "MEDIA_IMAGE_REUSE_TOO_HIGH".to_string(),
            detail: format!(
                "tỷ lệ tái dùng ảnh {:.0}% vượt trần {:.0}%",
                reuse * 100.0,
                b.max_image_reuse_ratio * 100.0
            ),
        });
    }

    let illus_ratio = inv.illustrated_scene_ratio();
    if (inv.total_scenes > 0 || long_enough)
        && b.min_illustrated_scene_ratio > 0.0
        && illus_ratio + 1e-9 < b.min_illustrated_scene_ratio
    {
        out.push(BudgetViolation {
            code: "MEDIA_TEXT_ONLY_TOO_HIGH".to_string(),
            detail: format!(
                "chỉ {:.0}% cảnh có hình minh họa (yêu cầu >= {:.0}%)",
                illus_ratio * 100.0,
                b.min_illustrated_scene_ratio * 100.0
            ),
        });
    }

    if long_enough && b.min_sfx_cues > 0 && inv.sfx_cues < b.min_sfx_cues {
        out.push(BudgetViolation {
            code: "MEDIA_SFX_UNDER_BUDGET".to_string(),
            detail: format!(
                "cần tối thiểu {} điểm nhấn âm thanh/SFX, hiện chỉ có {}",
                b.min_sfx_cues, inv.sfx_cues
            ),
        });
    }

    if b.require_bgm_mood && !inv.has_bgm_mood {
        out.push(BudgetViolation {
            code: "MEDIA_BGM_MOOD_MISSING".to_string(),
            detail: "thiếu cấu hình BGM mood phù hợp nội dung".to_string(),
        });
    }

    out
}

/// Verifies that every asset committed in `expected` (Director) is present in `delivered`
/// (Coder), emitting `CODER_ASSET_CONTRACT_DROPPED` for any missing item across all 4 layers.
#[must_use]
pub fn check_asset_contract(
    expected: &AssetContract,
    delivered: &AssetContract,
) -> Vec<ContractDrop> {
    let mut drops = Vec::new();
    let pairs: [(&str, &[String], &[String]); 4] = [
        (
            "blender_3d",
            &expected.blender_shots,
            &delivered.blender_shots,
        ),
        ("ai_image", &expected.ai_images, &delivered.ai_images),
        (
            "illustration",
            &expected.illustrations,
            &delivered.illustrations,
        ),
        ("audio_sfx", &expected.sfx_cues, &delivered.sfx_cues),
    ];

    for (kind, exp_list, del_list) in pairs {
        let have: BTreeSet<&str> = del_list.iter().map(String::as_str).collect();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for id in exp_list {
            if !seen.insert(id.as_str()) {
                continue;
            }
            if !have.contains(id.as_str()) {
                drops.push(ContractDrop {
                    code: "CODER_ASSET_CONTRACT_DROPPED".to_string(),
                    kind: kind.to_string(),
                    // CLONE_REASON: record dropped asset identifier in contract violation
                    asset_id: id.clone(),
                    detail: format!(
                        "Coder cắt bỏ tài sản '{id}' ({kind}) đã duyệt trong storyboard. \
                         Delivered {kind}: [{}]. Đối chiếu build/expected_contract.json với \
                         build/delivered_contract.json trước khi kết luận thiếu tài sản.",
                        del_list.join(", ")
                    ),
                });
            }
        }
    }
    drops
}

/// Validates raw Blind Critic pillar scores strictly against a [`RubricProfile`].
///
/// Fails closed if any rubric pillar is missing, any unexpected pillar is returned,
/// or any score exceeds its configured pillar `weight`.
///
/// # Errors
///
/// Returns an explanatory error string when the critic payload violates the rubric schema.
pub fn validate_critic_scores(
    rubric: &RubricProfile,
    raw_scores: &BTreeMap<String, (u32, Vec<String>)>,
) -> Result<(), String> {
    if raw_scores.is_empty() {
        return Err("critic returned empty pillars map".to_string());
    }
    for (name, rule) in &rubric.pillars {
        match raw_scores.get(name) {
            None => {
                return Err(format!("critic response missing required pillar '{name}'"));
            }
            Some((score, _)) if *score > rule.weight => {
                return Err(format!(
                    "critic pillar '{name}' score ({score}) exceeds max weight ({})",
                    rule.weight
                ));
            }
            Some(_) => {}
        }
    }
    for name in raw_scores.keys() {
        if !rubric.pillars.contains_key(name) {
            return Err(format!(
                "critic response contains unexpected pillar '{name}' not in rubric '{}'",
                rubric.name
            ));
        }
    }
    Ok(())
}

/// Evaluates pillar scores, fail floors, budget checks, and contract drops into a [`Scorecard`].
#[must_use]
pub fn evaluate_scorecard(
    rubric: &RubricProfile,
    raw_scores: &BTreeMap<String, (u32, Vec<String>)>,
    technical_passed: bool,
    budget_violations: Vec<BudgetViolation>,
    contract_drops: Vec<ContractDrop>,
) -> Scorecard {
    let mut pillars = Vec::with_capacity(rubric.pillars.len());
    let mut total_score = 0u32;
    let mut any_floor_failed = false;

    for (name, rule) in &rubric.pillars {
        let (raw, notes) = match raw_scores.get(name) {
            Some((s, n)) => {
                // CLONE_REASON: copy critic notes for pillar into Scorecard
                (*s, n.clone())
            }
            None => (0u32, Vec::new()),
        };
        let clamped = raw.min(rule.weight);
        let below_floor = clamped < rule.min_score;
        if below_floor {
            any_floor_failed = true;
        }
        total_score = total_score.saturating_add(clamped);
        pillars.push(PillarScore {
            // CLONE_REASON: populate pillar name in Scorecard
            name: name.clone(),
            score: clamped,
            weight: rule.weight,
            min_score: rule.min_score,
            below_floor,
            notes,
        });
    }

    let quality_ok = total_score >= rubric.min_total_score
        && !any_floor_failed
        && budget_violations.is_empty()
        && contract_drops.is_empty();

    let verdict = if !technical_passed {
        ScoreVerdict::Fail
    } else if quality_ok {
        ScoreVerdict::Pass
    } else if rubric.mode == RubricMode::Advisory {
        ScoreVerdict::Advisory
    } else {
        ScoreVerdict::Fail
    };

    Scorecard {
        // CLONE_REASON: record profile name in Scorecard output
        profile: rubric.name.clone(),
        // CLONE_REASON: record rubric version in Scorecard output
        rubric_version: rubric.version.clone(),
        mode: rubric.mode,
        verdict,
        total_score,
        min_total_score: rubric.min_total_score,
        technical_passed,
        pillars,
        budget_violations,
        contract_drops,
    }
}

/// Renders a concise Markdown summary of a [`Scorecard`] for CLI/PR display.
#[must_use]
pub fn render_scorecard_markdown(card: &Scorecard) -> String {
    let mut out = String::new();
    let verdict_str = match card.verdict {
        ScoreVerdict::Pass => "PASS",
        ScoreVerdict::Advisory => "ADVISORY",
        ScoreVerdict::Fail => "FAIL",
    };
    let _ = writeln!(
        out,
        "### Quality Scorecard — `{}` v{} ({verdict_str}: {}/100, ngưỡng {})\n",
        card.profile, card.rubric_version, card.total_score, card.min_total_score
    );
    out.push_str("| Trụ đánh giá | Điểm | Tối đa | Điểm liệt | Trạng thái |\n");
    out.push_str("| :--- | :---: | :---: | :---: | :--- |\n");
    for p in &card.pillars {
        let st = if p.below_floor { "LIỆT" } else { "OK" };
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {st} |",
            p.name, p.score, p.weight, p.min_score
        );
    }
    if !card.budget_violations.is_empty() {
        out.push_str("\n**Thiếu ngân sách đa phương tiện:**\n");
        for v in &card.budget_violations {
            let _ = writeln!(out, "- `{}`: {}", v.code, v.detail);
        }
    }
    if !card.contract_drops.is_empty() {
        out.push_str("\n**Tài sản bị cắt so với Hợp đồng Director:**\n");
        for d in &card.contract_drops {
            let _ = writeln!(out, "- `{}`: {}", d.code, d.detail);
        }
    }
    out
}
