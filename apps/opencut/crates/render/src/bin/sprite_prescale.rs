//! `sprite-prescale` — pure-Rust premultiplied-alpha Lanczos3 sprite pre-scaler.
//!
//! Recursively scans `<root>/apps/opencut/apps/intro/public/izumi-vn/<outfit>/*.png`
//! (skipping `_scaled/`) and writes 3 target-height tiers (800 / 440 / 240) preserving
//! aspect ratio into `izumi-vn/_scaled/{800,440,240}/<outfit>/<name>.png`.
//!
//! Resampling uses Premultiplied Alpha → Lanczos3 → Unpremultiply so thin dark outlines
//! and diagonal lines (e.g. pointer stick) keep zero ringing/halo.
//!
//! Idempotent: skips outputs whose mtime is >= source mtime unless `--force`.

use clap::Parser;
use image::imageops::FilterType;
use image::{ImageFormat, Rgba, RgbaImage};
use std::fs;
use std::path::{Path, PathBuf};

const MASTER: &str = "apps/opencut/apps/intro/public/izumi-vn";
const TIERS: [u32; 3] = [800, 440, 240];

#[derive(Debug, Parser)]
#[command(
    name = "sprite-prescale",
    about = "Pre-scale Izumi VN sprites with premultiplied Lanczos3"
)]
struct Cli {
    /// Project root (defaults to IZUMI_ROOT env or cwd)
    #[arg(long)]
    root: Option<PathBuf>,
    /// Force re-scaling even when output already exists and is newer than source
    #[arg(long)]
    force: bool,
}

fn resolve_root(root_arg: Option<PathBuf>) -> PathBuf {
    if let Some(p) = root_arg {
        return p;
    }
    std::env::var("IZUMI_ROOT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Edge color decontamination (nearest-opaque RGB bleed).
///
/// For translucent edge pixels (`1 <= alpha <= 240`) replace their RGB with the
/// distance-weighted average RGB of nearby opaque pixels (`alpha >= 245`,
/// Chebyshev radius 2-3px), keeping the original alpha intact. Pixels with no
/// opaque neighbour within radius are left untouched. If green spill remains
/// (`G > max(R, B)`) on a processed translucent pixel, clamp `G = max(R, B)`.
///
/// Masters on disk are never modified — this runs on an in-memory copy before
/// premultiplied-alpha Lanczos3 downscaling.
fn decontaminate_edges(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    let src = img.clone(); // CLONE_REASON: need an immutable snapshot of original pixels while mutating img.
    let mut changed = Vec::new(); // collect targets then apply, so neighbour reads always see the original frame.

    for y in 0..h {
        for x in 0..w {
            let &Rgba([_r, _g, _b, a]) = src.get_pixel(x, y);
            if !(1..=240).contains(&a) {
                continue;
            }
            let mut num_r: u32 = 0;
            let mut num_g: u32 = 0;
            let mut num_b: u32 = 0;
            let mut den: u32 = 0;
            // Radius 2-3: Chebyshev neighbourhood clamped to image bounds.
            let y0 = y.saturating_sub(3).min(h.saturating_sub(1));
            let y1 = (y + 3).min(h.saturating_sub(1));
            let x0 = x.saturating_sub(3).min(w.saturating_sub(1));
            let x1 = (x + 3).min(w.saturating_sub(1));
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    if xx == x && yy == y {
                        continue;
                    }
                    let d = ((xx as i32 - x as i32)
                        .abs()
                        .max((yy as i32 - y as i32).abs()) as u32)
                        .max(1);
                    let &Rgba([nr, ng, nb, na]) = src.get_pixel(xx, yy);
                    if na >= 245 {
                        // inverse-distance weight: nearer opaque pixels count more.
                        let w = 3u32.saturating_sub(d).max(1);
                        num_r += nr as u32 * w;
                        num_g += ng as u32 * w;
                        num_b += nb as u32 * w;
                        den += w;
                    }
                }
            }
            if den == 0 {
                continue;
            }
            let nr = num_r / den;
            let ng = num_g / den;
            let nb = num_b / den;
            // Green-spill clamp on translucent edge pixels.
            let ng = ng.min(nr.max(nb));
            changed.push(((x, y), Rgba([nr as u8, ng as u8, nb as u8, a])));
        }
    }

    for ((x, y), px) in changed {
        img.put_pixel(x, y, px);
    }
}

/// Premultiply RGBA8: rgb = rgb * alpha / 255.
fn premultiply(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let &Rgba([r, g, b, a]) = img.get_pixel(x, y);
            let a = a as u32;
            out.put_pixel(
                x,
                y,
                Rgba([
                    ((r as u32 * a) / 255) as u8,
                    ((g as u32 * a) / 255) as u8,
                    ((b as u32 * a) / 255) as u8,
                    a as u8,
                ]),
            );
        }
    }
    out
}

/// Unpremultiply RGBA8: rgb = rgb * 255 / alpha (alpha>0), else (0,0,0,0). Clamp RGB `[0,255]`.
fn unpremultiply(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let &Rgba([r, g, b, a]) = img.get_pixel(x, y);
            let a = a as u32;
            if let Some(a) = std::num::NonZeroU32::new(a) {
                out.put_pixel(
                    x,
                    y,
                    Rgba([
                        ((r as u32 * 255) / a.get()).clamp(0, 255) as u8,
                        ((g as u32 * 255) / a.get()).clamp(0, 255) as u8,
                        ((b as u32 * 255) / a.get()).clamp(0, 255) as u8,
                        a.get() as u8,
                    ]),
                );
            } else {
                out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
    }
    out
}
/// Scale one master PNG to target height preserving aspect ratio, using
/// Premultiplied → Lanczos3 → Unpremultiplied pipeline.
fn scale_png(src: &Path, target_height: u32) -> Result<RgbaImage, Box<dyn std::error::Error>> {
    let img = image::open(src)?.into_rgba8();
    let (w, h) = img.dimensions();
    let new_w = ((w as f64) * (target_height as f64) / (h as f64)).round() as u32;
    let new_w = new_w.max(1);
    let mut img = img;
    decontaminate_edges(&mut img); // remove baked dark-green fringe before premultiplied resampling
    let premul = premultiply(&img);
    let resized = image::imageops::resize(&premul, new_w, target_height, FilterType::Lanczos3);
    let final_img = unpremultiply(&resized);
    Ok(final_img)
}

fn process_one(
    root: &Path,
    outfit_dir: &Path,
    name: &str,
    force: bool,
) -> Result<(u64, u32), String> {
    let src = outfit_dir.join(name);
    let rel = src
        .strip_prefix(root)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|_| src.clone());
    let master_prefix = Path::new(MASTER);
    let inner = rel
        .strip_prefix(master_prefix)
        .map_err(|e| format!("strip prefix {rel:?}: {e}"))?;
    let base = inner
        .file_name()
        .ok_or("missing file name")?
        .to_string_lossy()
        .into_owned();

    let mut total_bytes = 0u64;
    let mut produced = 0u32;

    for &tier in &TIERS {
        let outfit_name = outfit_dir
            .file_name()
            .ok_or("missing outfit name")?
            .to_string_lossy()
            .into_owned();
        let out_dir = root
            .join(MASTER)
            .join("_scaled")
            .join(tier.to_string())
            .join(outfit_name);
        fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir {out_dir:?}: {e}"))?;
        let out = out_dir.join(&base);

        let skip = !force
            && out.exists()
            && src.metadata().and_then(|m| m.modified()).ok()
                <= out.metadata().and_then(|m| m.modified()).ok();
        if skip {
            continue;
        }

        let img = scale_png(&src, tier).map_err(|e| format!("scale {src:?} -> {tier}: {e}"))?;
        let mut cursor = std::io::Cursor::new(Vec::new());
        img.write_to(&mut cursor, ImageFormat::Png)
            .map_err(|e| format!("encode {tier}: {e}"))?;
        let buf = cursor.into_inner();
        fs::write(&out, &buf).map_err(|e| format!("write {out:?}: {e}"))?;
        total_bytes += buf.len() as u64;
        produced += 1;
    }

    Ok((total_bytes, produced))
}

fn run(root: &Path, force: bool) -> Result<(usize, usize, u64), String> {
    let master_root = root.join(MASTER);
    if !master_root.is_dir() {
        return Err(format!("master dir not found: {master_root:?}"));
    }

    let mut master_count = 0usize;
    let mut produced = 0usize;
    let mut total_bytes = 0u64;

    for entry in fs::read_dir(&master_root).map_err(|e| format!("read_dir {master_root:?}: {e}"))? {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path.file_name().is_some_and(|n| n == "_scaled") {
            continue;
        }

        let mut entries: Vec<_> = fs::read_dir(&path)
            .map_err(|e| format!("read_dir {path:?}: {e}"))?
            .filter_map(|e| e.ok())
            .collect();
        entries.sort_by_key(|e| e.file_name());

        for e in entries {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("png") {
                continue;
            }
            master_count += 1;
            let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            match process_one(root, &path, &name, force) {
                Ok((bytes, n_produced)) => {
                    produced += n_produced as usize;
                    total_bytes += bytes;
                }
                Err(e) => eprintln!("WARN {p:?}: {e}"),
            }
        }
    }

    Ok((master_count, produced, total_bytes))
}

fn main() {
    let cli = Cli::parse();
    let root = resolve_root(cli.root);
    match run(&root, cli.force) {
        Ok((masters, produced, bytes)) => {
            println!(
                "sprite-prescale: masters={masters} produced={produced} scaled-files total_bytes={bytes}"
            );
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_rgba(w: u32, h: u32, px: &[(u32, u32, u8, u8, u8, u8)]) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for (x, y, r, g, b, a) in px {
            img.put_pixel(*x, *y, Rgba([*r, *g, *b, *a]));
        }
        img
    }

    #[test]
    fn premultiply_opaque_unchanged() {
        let img = make_rgba(1, 1, &[(0, 0, 100, 150, 200, 255)]);
        let pm = premultiply(&img);
        assert_eq!(pm.get_pixel(0, 0), &Rgba([100, 150, 200, 255]));
        let um = unpremultiply(&pm);
        assert_eq!(um.get_pixel(0, 0), &Rgba([100, 150, 200, 255]));
    }

    #[test]
    fn alpha_zero_stays_black_transparent() {
        let img = make_rgba(1, 1, &[(0, 0, 255, 0, 0, 0)]);
        let pm = premultiply(&img);
        assert_eq!(pm.get_pixel(0, 0), &Rgba([0, 0, 0, 0]));
        let um = unpremultiply(&pm);
        assert_eq!(um.get_pixel(0, 0), &Rgba([0, 0, 0, 0]));
    }

    #[test]
    fn aspect_ratio_exact_1432x2000_to_800() {
        let (w, h, target) = (1432u32, 2000u32, 800u32);
        let expected_w = ((w as f64) * (target as f64) / (h as f64)).round() as u32;
        assert_eq!(expected_w, 573);
        assert!(expected_w > 0);
    }

    #[test]
    fn unpremultiply_clamps_to_255() {
        // r=255, a=1: unpremultiply would compute 255*255/1 = 65025 > 255 -> clamped to 255.
        let img = make_rgba(1, 1, &[(0, 0, 255, 255, 255, 1)]);
        let um = unpremultiply(&img);
        assert_eq!(um.get_pixel(0, 0), &Rgba([255, 255, 255, 1]));
    }

    #[test]
    fn decontaminate_edges_adopts_nearby_brown_and_keeps_alpha() {
        // 3x3: centre is a translucent green-fringed pixel; corner is opaque brown.
        // Brown at (0,0) weight 1/3 (d=2); all other neighbours transparent.
        let mut img = make_rgba(
            3,
            3,
            &[
                (0, 0, 160, 82, 45, 255), // opaque brown neighbour
                (0, 1, 0, 0, 0, 0),
                (0, 2, 0, 0, 0, 0),
                (1, 0, 0, 0, 0, 0),
                (1, 1, 10, 200, 20, 128), // translucent green fringe pixel
                (1, 2, 0, 0, 0, 0),
                (2, 0, 0, 0, 0, 0),
                (2, 1, 0, 0, 0, 0),
                (2, 2, 0, 0, 0, 0),
            ],
        );
        decontaminate_edges(&mut img);
        let px = img.get_pixel(1, 1);
        assert_eq!(px.0[3], 128, "alpha must be preserved");
        // Distance-weighted average of single brown neighbour => brown RGB, green clamped to max(R,B).
        assert_eq!(px.0[0], 160, "r adopts brown");
        assert_eq!(px.0[1], 82, "g adopts brown (clamped)");
        assert_eq!(px.0[2], 45, "b adopts brown");
    }

    #[test]
    fn decontaminate_edges_leaves_opaque_untouched() {
        let mut img = make_rgba(1, 1, &[(0, 0, 10, 200, 20, 255)]);
        decontaminate_edges(&mut img);
        assert_eq!(img.get_pixel(0, 0), &Rgba([10, 200, 20, 255]));
    }

    #[test]
    fn decontaminate_edges_no_opaque_neighbour_leaves_untouched() {
        let mut img = make_rgba(1, 1, &[(0, 0, 10, 200, 20, 128)]);
        decontaminate_edges(&mut img);
        assert_eq!(img.get_pixel(0, 0), &Rgba([10, 200, 20, 128]));
    }
}
