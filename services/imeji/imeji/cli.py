"""Command-line interface for imeji (init, import-izumi, slice-sheet, budget, serve, export)."""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

from PIL import Image

from .budget import get_budget_status, set_bucket_caps
from .cache import compute_exact_hash, register_asset
from .config import BASE_DIR, DB_PATH, HARD_CAP_VND
from .db import init_db
from .embeddings import backfill_embeddings
from .generator import collect_batch_jobs
from .layers import compose_izumi_frame, ensure_starter_layers, get_layers_dir
from .postprocess import auto_qc_image, compute_phash, export_png_webp, reject_to_raw, slice_sprite_sheet
from .qbank_bridge import plan_qbank_batch
from .scenes import import_flow_asset, scan_flow_inbox


def cmd_init(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    conn.close()
    print(json.dumps({"status": "ok", "db_path": str(args.db)}, ensure_ascii=False))
    return 0


def cmd_budget(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    try:
        if getattr(args, "izumi_only", False):
            status = set_bucket_caps(
                conn,
                izumi_vnd=HARD_CAP_VND,
                illustrations_vnd=0,
                experimental_vnd=0,
                billing_month=args.month,
            )
        else:
            status = get_budget_status(conn, billing_month=args.month)
        print(json.dumps(status, indent=2, ensure_ascii=False))
        return 0
    finally:
        conn.close()


def cmd_import_izumi(args: argparse.Namespace) -> int:
    outfits_dir = Path(args.base_dir) / "assets" / "characters" / "izumi" / "outfits"
    if not outfits_dir.exists():
        print(f"Outfits directory not found: {outfits_dir}", file=sys.stderr)
        return 1

    conn = init_db(args.db)
    imported = 0
    skipped = 0
    webp_generated = 0

    try:
        for outfit_dir in sorted(outfits_dir.iterdir()):
            if not outfit_dir.is_dir():
                continue
            outfit_name = outfit_dir.name
            for png_path in sorted(outfit_dir.glob("*.png")):
                stem = png_path.stem
                concept_id = f"izumi:{outfit_name.lower()}"
                variant_key = stem
                exact = compute_exact_hash(concept_id, "izumi_chibi_v2", "1432x2000", variant_key)
                exists = conn.execute(
                    "SELECT asset_id FROM assets WHERE exact_hash = ?",
                    (exact,),
                ).fetchone()
                if exists is not None:
                    skipped += 1
                    continue

                with Image.open(png_path) as img:
                    w, h = img.size
                    phash = compute_phash(img)
                    webp_path = png_path.with_suffix(".webp")
                    if not webp_path.exists():
                        img.save(webp_path, format="WEBP", quality=88)
                        webp_generated += 1

                png_rel = png_path.relative_to(args.base_dir).as_posix()
                webp_rel = webp_path.relative_to(args.base_dir).as_posix()
                register_asset(
                    conn,
                    concept_id=concept_id,
                    asset_type="character_full",
                    style_preset="izumi_chibi_v2",
                    aspect_ratio=f"{w}x{h}" if (w, h) == (1432, 2000) else "1432x2000",
                    variant_key=variant_key,
                    derivation_method="manual_import",
                    png_relpath=png_rel,
                    webp_relpath=webp_rel,
                    width=w,
                    height=h,
                    png_bytes=png_path.stat().st_size,
                    webp_bytes=webp_path.stat().st_size,
                    phash=phash,
                    qc_status="approved",
                    tags=["izumi", outfit_name, stem],
                )
                imported += 1

        print(
            json.dumps(
                {
                    "status": "ok",
                    "imported": imported,
                    "skipped_existing": skipped,
                    "webp_generated": webp_generated,
                },
                indent=2,
                ensure_ascii=False,
            )
        )
        return 0
    finally:
        conn.close()


def cmd_slice_sheet(args: argparse.Namespace) -> int:
    sheet_path = Path(args.sheet)
    if not sheet_path.exists():
        print(f"Sheet not found: {sheet_path}", file=sys.stderr)
        return 1

    out_dir = Path(args.base_dir) / "assets" / "characters" / "izumi" / "outfits" / args.outfit
    names = [n.strip() for n in args.names.split(",")] if args.names else []

    with Image.open(sheet_path) as sheet_img:
        frames = slice_sprite_sheet(sheet_img, rows=args.rows, cols=args.cols, bg_mode=args.bg_mode)

    passed = 0
    rejected = 0
    for idx, (frame, _meta) in enumerate(frames):
        stem = names[idx] if idx < len(names) and names[idx] else f"{args.prefix}_{idx + 1:02d}"
        ok, report = auto_qc_image(frame, expected_size=(1432, 2000), check_foot_anchor=True)
        if ok:
            export_png_webp(frame, out_dir, stem)
            passed += 1
        else:
            reject_to_raw(frame, f"{stem}.png", report)
            rejected += 1

    print(
        json.dumps(
            {"status": "ok", "outfit": args.outfit, "passed": passed, "rejected": rejected, "out_dir": str(out_dir)},
            indent=2,
            ensure_ascii=False,
        )
    )
    return 0


def cmd_serve(args: argparse.Namespace) -> int:
    import os
    import socket
    import threading
    import time
    import webbrowser
    import uvicorn
    from .server import app

    headless = args.no_browser or os.environ.get("IMEJI_HEADLESS", "").strip().lower() in {"1", "true", "yes"}
    url = f"http://{args.host}:{args.port}/"

    # Check if server is already listening on host:port
    already_running = False
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.settimeout(0.5)
        if sock.connect_ex((args.host, args.port)) == 0:
            already_running = True

    if already_running:
        if not headless:
            webbrowser.open(url)
        if not args.quiet:
            print(json.dumps({"status": "already_running", "url": url}, ensure_ascii=False))
        return 0

    if not headless:
        def _open_browser() -> None:
            time.sleep(1.0)
            webbrowser.open(url)

        threading.Thread(target=_open_browser, daemon=True).start()

    uvicorn.run(app, host=args.host, port=args.port, reload=False, log_level="warning" if args.quiet else "info")
    return 0


def cmd_autostart(args: argparse.Namespace) -> int:
    """Register or remove imeji background autostart on Windows user login (HKCU Run, no admin required)."""
    import winreg

    run_key = r"Software\Microsoft\Windows\CurrentVersion\Run"
    value_name = "ImejiServer8001"
    exe_path = Path(sys.executable).resolve() if getattr(sys, "frozen", False) else (Path(args.base_dir) / "dist" / "imeji.exe")

    if args.disable:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, run_key, 0, winreg.KEY_SET_VALUE) as key:
            try:
                winreg.DeleteValue(key, value_name)
            except FileNotFoundError:
                pass
        print(json.dumps({"status": "disabled", "name": value_name}))
        return 0

    if not exe_path.exists():
        print(f"imeji.exe not found at {exe_path}. Build it first.", file=sys.stderr)
        return 1

    # Use a tiny VBScript wrapper so Windows starts imeji.exe completely hidden (no console window)
    vbs_path = Path(args.base_dir) / "imeji_bg.vbs"
    vbs_path.write_text(
        f'Set WshShell = CreateObject("WScript.Shell")\n'
        f'WshShell.Run """{exe_path}"" serve --no-browser --quiet", 0, False\n',
        encoding="utf-8",
    )
    cmd_val = f'wscript.exe "{vbs_path}"'
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, run_key, 0, winreg.KEY_SET_VALUE) as key:
        winreg.SetValueEx(key, value_name, 0, winreg.REG_SZ, cmd_val)

    print(json.dumps({"status": "enabled", "name": value_name, "command": cmd_val}, ensure_ascii=False))
    return 0


def cmd_collect_batch(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    try:
        res = collect_batch_jobs(
            conn,
            job_id=args.job_id,
            qc_status=args.qc_status,
            base_dir=Path(args.base_dir),
        )
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return 0
    finally:
        conn.close()


def cmd_compose_izumi(args: argparse.Namespace) -> int:
    layers_dir = get_layers_dir(Path(args.base_dir))
    if args.init_starter:
        init_res = ensure_starter_layers(layers_dir, overwrite=args.overwrite)
        print(json.dumps(init_res, indent=2, ensure_ascii=False))
        if not args.out:
            return 0
    img = compose_izumi_frame(
        layers_dir,
        body=args.body,
        outfit=args.outfit,
        eyes=args.eyes,
        eyebrows=args.eyebrows,
        mouth=args.mouth,
    )
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    fmt = "WEBP" if out_path.suffix.lower() == ".webp" else "PNG"
    img.save(out_path, format=fmt)
    print(json.dumps({"status": "ok", "out": str(out_path), "size": list(img.size)}, ensure_ascii=False))
    return 0


def cmd_backfill_embeddings(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    try:
        res = backfill_embeddings(conn, style_preset=args.style_preset)
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return 0
    finally:
        conn.close()


def cmd_plan_qbank(args: argparse.Namespace) -> int:
    records = None
    if args.input:
        records = json.loads(Path(args.input).read_text(encoding="utf-8"))
    levels = tuple(s.strip().upper() for s in args.levels.split(",") if s.strip())
    conn = init_db(args.db)
    try:
        res = plan_qbank_batch(
            conn,
            records=records,
            qbank_url=args.qbank_url,
            style_preset=args.style_preset,
            aspect_ratio=args.aspect_ratio,
            level_filter=levels,
            dry_run=not args.apply,
            base_dir=Path(args.base_dir),
        )
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return 0
    finally:
        conn.close()


def cmd_import_flow(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    try:
        if args.scan_inbox or not args.path:
            res = scan_flow_inbox(conn, qc_status=args.qc_status, base_dir=Path(args.base_dir))
        else:
            res = import_flow_asset(
                conn,
                file_path=args.path,
                category=args.category,
                concept_id=args.concept_id,
                qc_status=args.qc_status,
                base_dir=Path(args.base_dir),
            )
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return 0
    finally:
        conn.close()


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="imeji", description="imeji shared image asset CLI")
    parser.add_argument("--db", default=str(DB_PATH), help="Path to SQLite database (imeji.db)")
    parser.add_argument("--base-dir", default=str(BASE_DIR), help="Root directory of imeji repo")

    sub = parser.add_subparsers(dest="command", required=True)

    p_init = sub.add_parser("init", help="Initialize imeji.db schema and Budget Guard triggers")
    p_init.set_defaults(func=cmd_init)

    p_budget = sub.add_parser("budget", help="Show monthly budget status and bucket remaining")
    p_budget.add_argument("--month", default=None, help="Billing month YYYY-MM")
    p_budget.add_argument("--izumi-only", action="store_true", help="Dedicate 100%% of monthly cap to Izumi assets")
    p_budget.set_defaults(func=cmd_budget)

    p_imp = sub.add_parser("import-izumi", help="Import existing Izumi outfits into imeji.db and generate WebP")
    p_imp.set_defaults(func=cmd_import_izumi)

    p_slice = sub.add_parser("slice-sheet", help="Slice a Nano Banana Pro / Gemini sprite sheet into 1432x2000 outfits")
    p_slice.add_argument("sheet", help="Path to source sprite sheet image")
    p_slice.add_argument("--outfit", required=True, help="Target outfit folder name under outfits/")
    p_slice.add_argument("--rows", type=int, default=2)
    p_slice.add_argument("--cols", type=int, default=3)
    p_slice.add_argument("--bg-mode", choices=["chroma_green", "rembg", "none"], default="chroma_green")
    p_slice.add_argument("--prefix", default="O01_E")
    p_slice.add_argument("--names", default="", help="Comma-separated frame stems")
    p_slice.set_defaults(func=cmd_slice_sheet)

    p_serve = sub.add_parser("serve", help="Run FastAPI server (default port 8001)")
    p_serve.add_argument("--host", default="127.0.0.1")
    p_serve.add_argument("--port", type=int, default=8001)
    p_serve.add_argument("--no-browser", action="store_true", help="Do not open Web UI in browser automatically")
    p_serve.add_argument("--quiet", action="store_true", help="Reduce uvicorn log output")
    p_serve.set_defaults(func=cmd_serve)

    p_auto = sub.add_parser("autostart", help="Enable/disable hidden autostart on Windows login")
    p_auto.add_argument("--disable", action="store_true", help="Remove Windows login autostart")
    p_auto.set_defaults(func=cmd_autostart)

    p_collect = sub.add_parser("collect-batch", help="Poll submitted Gemini Batch jobs and ingest results")
    p_collect.add_argument("--job-id", default=None, help="Optional specific provider_batch_job_id")
    p_collect.add_argument("--qc-status", choices=["pending", "approved"], default="pending")
    p_collect.set_defaults(func=cmd_collect_batch)

    p_comp = sub.add_parser("compose-izumi", help="Validate/init Izumi layers and compose a 1432x2000 RGBA frame")
    p_comp.add_argument("--body", default="default")
    p_comp.add_argument("--outfit", default=None)
    p_comp.add_argument("--eyes", default="open")
    p_comp.add_argument("--eyebrows", default="neutral")
    p_comp.add_argument("--mouth", default="closed")
    p_comp.add_argument("--out", default="", help="Output PNG/WebP path")
    p_comp.add_argument("--init-starter", action="store_true", help="Create missing starter RGBA layers")
    p_comp.add_argument("--overwrite", action="store_true", help="Overwrite existing starter layers")
    p_comp.set_defaults(func=cmd_compose_izumi)

    p_emb = sub.add_parser("backfill-embeddings", help="Index 0-VND semantic embeddings for approved assets")
    p_emb.add_argument("--style-preset", default=None)
    p_emb.set_defaults(func=cmd_backfill_embeddings)

    p_qb = sub.add_parser("plan-qbank", help="Scan QBank N5-N4 items and plan a minna_flat_v1 batch (dry_run by default)")
    p_qb.add_argument("--input", default=None, help="Optional JSON file of QBank records")
    p_qb.add_argument("--qbank-url", default=os.environ.get("QBANK_URL", "http://127.0.0.1:8765"))
    p_qb.add_argument("--style-preset", default="minna_flat_v1")
    p_qb.add_argument("--aspect-ratio", default="16:9")
    p_qb.add_argument("--levels", default="N5,N4")
    p_qb.add_argument("--apply", action="store_true", help="Actually enqueue into batch_queue (default is dry_run)")
    p_qb.set_defaults(func=cmd_plan_qbank)

    p_flow = sub.add_parser("import-flow", help="Import Google Flow intro/outro/background (video or image) at 0 VND")
    p_flow.add_argument("path", nargs="?", default="", help="Path to video/image file (omit with --scan-inbox)")
    p_flow.add_argument("--category", choices=["intro", "outro", "background"], default="background")
    p_flow.add_argument("--concept-id", default=None)
    p_flow.add_argument("--qc-status", choices=["pending", "approved"], default="approved")
    p_flow.add_argument("--scan-inbox", action="store_true", help="Scan raw/google_flow/{intro,outro,background}/")
    p_flow.set_defaults(func=cmd_import_flow)

    return parser


def main(argv: list[str] | None = None) -> int:
    raw_argv = sys.argv[1:] if argv is None else argv
    if not raw_argv:
        raw_argv = ["serve"]
    parser = build_parser()
    args = parser.parse_args(raw_argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
