"""Dòng lệnh `izumi` (chạy bằng `python -m izumi ...` hoặc `izumi.cmd` / `./izumi`)."""
from __future__ import annotations

import argparse
import json
import sys

from . import __version__, doctor, gpu, repos
from .registry import Registry, RegistryError, config_path, init_config
from .supervisor import Supervisor, SupervisorError

ICON = {"up": "●", "down": "○", "starting": "◐", "tool": "◆"}
LEVEL = {"ok": "✓", "warn": "!", "fail": "✗"}


def _out(data, as_json: bool, render) -> None:
    if as_json:
        print(json.dumps(data, ensure_ascii=False, indent=2, default=str))
    else:
        render(data)


def _print_results(results) -> int:
    for r in results:
        mark = "✓" if r.ok else "✗"
        first, *rest = (r.detail or "").split("\n")
        print(f"{mark} {r.name:<12} {r.action:<10} {first}")
        for ln in rest:
            print(f"    {ln}")
    return 0 if all(r.ok for r in results) else 1


def cmd_status(reg: Registry, a) -> int:
    rows = Supervisor(reg).status(a.services or None)

    def render(rows):
        for r in rows:
            where = r["url"] or "(CLI)"
            extra = f"pid {r['pid']}" if r["managed"] else ""
            lat = f"{r['latency_ms']} ms" if r["state"] == "up" and r["latency_ms"] is not None else ""
            print(f"{ICON.get(r['state'], '?')} {r['name']:<12} {r['state']:<9} {where:<24} {lat:<7} {extra}")
            if r["state"] in ("down", "starting") and r["detail"]:
                print(f"    {r['detail']}")

    _out(rows, a.json, render)
    return 0


def cmd_up(reg: Registry, a) -> int:
    return _print_results(Supervisor(reg).start(a.services or None, with_deps=not a.no_deps, wait=not a.no_wait))


def cmd_down(reg: Registry, a) -> int:
    res = Supervisor(reg).stop(a.services or None, with_dependents=not a.only)
    if not res:
        print("Không có dịch vụ nào do izumi bật.")
        return 0
    return _print_results(res)


def cmd_restart(reg: Registry, a) -> int:
    return _print_results(Supervisor(reg).restart(a.services))


def cmd_logs(reg: Registry, a) -> int:
    reg.get(a.service)
    sup = Supervisor(reg)
    if a.follow:
        try:
            sup.follow(a.service, a.lines)
        except KeyboardInterrupt:
            pass
        return 0
    lines = sup.tail(a.service, a.lines)
    if not lines:
        print(f"Chưa có log cho {a.service} (chỉ có log khi izumi bật dịch vụ này).")
    print("\n".join(lines))
    return 0


def cmd_doctor(reg: Registry, a) -> int:
    checks = doctor.run(reg, check_modules=not a.quick)

    def render(checks):
        group = None
        for c in checks:
            if c.group != group:
                group = c.group
                print(f"\n[{group}]")
            print(f"  {LEVEL[c.level]} {c.name:<22} {c.detail}")
            if c.hint and c.level != "ok":
                print(f"      → {c.hint}")
        s = doctor.summary(checks)
        print(f"\n{s['ok']} ổn · {s['warn']} cảnh báo · {s['fail']} lỗi")

    _out([c.to_dict() for c in checks] if a.json else checks, a.json, render)
    return 1 if any(c.level == "fail" for c in checks) else 0


def cmd_repos(reg: Registry, a) -> int:
    if a.action == "pull":
        out = repos.pull_all(reg)
        _out(out, a.json, lambda rows: [print(f"{'✓' if r['ok'] else '✗'} {r['key']:<10} {r['detail']}") for r in rows])
        return 0 if all(r["ok"] for r in out) else 1
    rows = repos.status_all(reg, fetch=a.fetch)

    def render(rows):
        for r in rows:
            if r["state"] in ("missing", "not_git"):
                print(f"- {r['key']:<10} {'không tìm thấy' if r['state'] == 'missing' else 'không phải git: ' + r['path']}")
                continue
            sync = ""
            if r["upstream"]:
                sync = " ".join(x for x in (f"↑{r['ahead']}" if r["ahead"] else "", f"↓{r['behind']}" if r["behind"] else "") if x)
            state = "sạch" if r["state"] == "clean" else f"{r['changed']} file sửa"
            lc = r["last_commit"]
            print(f"{'✓' if r['state'] == 'clean' else '!'} {r['key']:<10} {r['branch']:<28} {state:<12} {sync:<8} "
                  f"{lc['hash']} {lc['date']} {lc['subject'][:60]}")

    _out(rows, a.json, render)
    return 0


def cmd_capacity(reg: Registry, a) -> int:
    import time

    from . import capacity, pipeline

    t0 = time.monotonic()
    ov = pipeline.overview(reg)
    rep = capacity.report(reg, ov, (time.monotonic() - t0) * 1000)
    mark = {"ok": "✓", "warn": "!", "over": "✗", "unknown": "?"}

    def render(rep):
        for m in rep["metrics"]:
            print(f"{mark[m['level']]} {m['label']:<34} {m['detail']}")
            if m["next_step"]:
                print(f"      → {m['next_step']}")
        print("\nNgưỡng: izumi.json > limits (mặc định theo docs/SCALING.md).")

    _out(rep, a.json, render)
    return 0


def cmd_config(reg: Registry, a) -> int:
    if a.action == "init":
        path = config_path()
        if path.exists() and not a.force:
            print(f"{path} đã có. Dùng --force để ghi đè.", file=sys.stderr)
            return 1
        path.write_text(json.dumps(init_config(reg), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"Đã ghi {path}. Sửa đường dẫn repo / cổng nếu cần rồi chạy `izumi doctor`.")
        return 0
    print(json.dumps(reg.to_dict(), ensure_ascii=False, indent=2))
    return 0


def _print_actions(rows: list[dict], as_json: bool) -> int:
    def render(rows):
        for r in rows:
            print(f"{'✓' if r['ok'] else '✗'} {r['action']:<8} {r['name']:<44} {r['detail']}")

    _out(rows, as_json, render)
    return 0 if all(r["ok"] for r in rows) else 1


def cmd_link(reg: Registry, a) -> int:
    from . import machine

    if a.status:
        rows = machine.link_status(reg)
        mark = {"ok": "✓", "missing": "✗", "wrong": "✗", "no_target": "✗", "real_dir": "!", "unresolved": "?"}
        _out(rows, a.json, lambda rows: [print(f"{mark[r['state']]} {r['name']:<44} {r['detail']}") for r in rows])
        return 0 if all(r["state"] == "ok" or r["optional"] for r in rows) else 1
    return _print_actions(machine.make_links(reg, include_optional=a.all, dry_run=a.dry_run), a.json)


def cmd_data(reg: Registry, a) -> int:
    from . import machine

    if a.action == "seed":
        if not a.source:
            print("cần --from <thư mục chứa repo cũ>, ví dụ --from D:/AI", file=sys.stderr)
            return 2
        from pathlib import Path

        return _print_actions(machine.seed_data(reg, Path(a.source), include_optional=a.all,
                                                dry_run=a.dry_run, move=a.move), a.json)
    rows = machine.data_report(reg, sizes=not a.no_size)

    def render(rows):
        total = 0
        for r in rows:
            if not r["exists"]:
                size = "thiếu"
            elif r["bytes"] is None:
                size = "có"
            else:
                size = machine.human(r["bytes"]) + ("+" if r["approx"] else "")
            total += r["bytes"] or 0
            note = f"  ({r['note']})" if r["note"] else ""
            print(f"{'✓' if r['exists'] else '!'} {size:>10}  {r['name']:<48} {r['path']}{note}")
        if not a.no_size:
            print(f"\nTổng: {machine.human(total)}.", end=" ")
        print("Chép các mục này khi chuyển máy (Syncthing, rclone hoặc copy tay);"
              " sang repo gộp từ repo cũ: `izumi data seed --from D:/AI`.")

    _out(rows, a.json, render)
    return 0


def cmd_setup(reg: Registry, a) -> int:
    from . import machine

    return _print_actions(machine.setup(reg, deps=a.deps, include_optional=a.all, dry_run=a.dry_run), a.json)


def cmd_env(reg: Registry, a) -> int:
    from . import machine

    env = machine.env_vars(reg)
    if a.json:
        print(json.dumps(env, ensure_ascii=False, indent=2))
    elif a.shell == "sh":
        print("\n".join(f"export {k}='{v}'" for k, v in env.items()))
    elif a.shell == "dotenv":
        print("\n".join(f"{k}={v}" for k, v in env.items()))
    else:
        print("\n".join(f"$env:{k} = '{v}'" for k, v in env.items()))
    return 0


def cmd_lessons(reg: Registry, a) -> int:
    from pathlib import Path

    from . import lessons, machine

    root = lessons.lessons_dir(reg, a.root)
    if root is None or not root.is_dir():
        print(f"không thấy thư mục lessons ({root}); dùng --root", file=sys.stderr)
        return 2
    dest_s = a.to or (reg.config.get("lessons") or {}).get("archive")
    if a.action in ("archive", "restore") and not dest_s:
        print("cần --to <kho lưu trữ> (hoặc izumi.json > lessons.archive)", file=sys.stderr)
        return 2
    h = machine.human
    if a.action == "report":
        rows = lessons.plan(root, days=a.days)

        def render(rows):
            for r in rows:
                mark = "→" if r["eligible"] else " "
                print(f"{mark} {r['lesson']:<34} {h(r['total']):>9}  trung gian {h(r['movable_bytes']):>9}  {r['reason']}")
            ok = [r for r in rows if r["eligible"]]
            print(f"\n{len(rows)} bài, {h(sum(r['total'] for r in rows))}. Lưu trữ được {len(ok)} bài, "
                  f"giải phóng {h(sum(r['movable_bytes'] for r in ok))} (`izumi lessons archive --to <kho>`).")

        _out(rows, a.json, render)
        return 0
    if a.action == "relocate":
        if not (a.old and a.new):
            print("cần --old <gốc cũ> --new <gốc mới>, ví dụ --old D:\\AI\\OPENCUT --new D:\\AI\\izumi-studio\\apps\\opencut",
                  file=sys.stderr)
            return 2
        backup = Path(a.backup) if a.backup else root.parent / ".izumi-relocate-backup"
        rows = lessons.relocate(root, a.old, a.new, backup=backup, apply=a.apply)
        for db in a.db or []:
            for r in lessons.relocate_sqlite(Path(db), a.old, a.new, backup=backup, apply=a.apply):
                rows.append({"file": f"{Path(db).name}:{r['table']}", "replacements": r["replacements"]})

        def render(rows):
            for r in rows:
                print(f"{'sửa' if a.apply else 'sẽ sửa':<7} {r['replacements']:>3}  {r['file']}")
            print(f"\n{len(rows)} file, {sum(r['replacements'] for r in rows)} chỗ."
                  + (f" Bản gốc chép vào {backup}." if a.apply else " Chưa ghi gì: thêm --apply."))

        _out(rows, a.json, render)
        return 0
    dest = Path(dest_s)
    if a.action == "archive":
        try:
            rows = lessons.archive(root, dest, days=a.days, only=a.lessons or None, apply=a.apply)
        except ValueError as e:
            print(f"izumi: {e}", file=sys.stderr)
            return 2

        def render(rows):
            for r in rows:
                print(f"{r['action']:<10} {r['lesson']:<34} {h(r['movable_bytes']):>9}  {', '.join(r['movable'])[:90]}")
            total = h(sum(r["movable_bytes"] for r in rows))
            print(f"\n{len(rows)} bài, {total}." + ("" if a.apply else " Chưa chuyển gì: thêm --apply để chuyển."))

        _out(rows, a.json, render)
        return 0
    if not a.lessons:
        print("ghi tên bài cần khôi phục", file=sys.stderr)
        return 2
    code = 0
    for name in a.lessons:
        try:
            res = lessons.restore(dest, name, apply=a.apply)
        except KeyError as e:
            print(f"izumi: {e}", file=sys.stderr)
            code = 2
            continue
        _out(res, a.json, lambda r: print(json.dumps(r, ensure_ascii=False)))
    return code


def cmd_contracts(reg: Registry, a) -> int:
    from . import contracts

    found = contracts.check(reg, scan_code=not a.quick)
    mark = {"ok": "✓", "warn": "!", "fail": "✗"}

    def render(found):
        for f in found:
            if f.level == "ok" and not a.verbose:
                continue
            print(f"{mark[f.level]} {f.service:<12} {f.kind:<10} {f.detail}")
            if f.where and f.level != "ok":
                print(f"      {f.where}")
        s = contracts.summary(found)
        print(f"\n{s['ok']} khớp · {s['warn']} cảnh báo · {s['fail']} lệch")

    _out([f.to_dict() for f in found] if a.json else found, a.json, render)
    return 1 if any(f.level == "fail" for f in found) else 0


def cmd_mcp_config(reg: Registry, a) -> int:
    from pathlib import Path

    from . import machine

    data = machine.project_mcp_json(reg, profile=a.profile)
    text = json.dumps(data, ensure_ascii=False, indent=2) + "\n"
    if a.write is None:
        print(text, end="")
        return 0
    path = Path(a.write) if a.write else reg.studio / ".mcp.json"
    if path.exists() and not a.force:
        print(f"{path} đã có. Dùng --force để ghi đè.", file=sys.stderr)
        return 1
    path.write_text(text, encoding="utf-8")
    print(f"Đã ghi {path} (MCP gateway izumi, hồ sơ {a.profile}). Mở Claude Code ở {path.parent} để dùng.")
    return 0


def _skill_path(reg: Registry):
    base = reg.repos["opencut"].path if "opencut" in reg.repos else None
    return base / ".claude" / "skills" / "soan-bai-video" / "SKILL.md" if base else None


def cmd_commands(reg: Registry, a) -> int:
    from .commands import Catalog, CommandError, update_skill

    cat = Catalog(reg).load(refresh=not a.cached, start=a.start)
    if a.write_skill:
        path = _skill_path(reg)
        if path is None or not path.is_file():
            print(f"izumi: không thấy SKILL.md ({path})", file=sys.stderr)
            return 2
        print(f"{path}: {update_skill(path, cat)}")
        return 0
    if a.markdown:
        print(cat.markdown(), end="")
        return 0
    target = a.target
    if target and ("." in target or "__" in target):
        try:
            c = cat.get(target)
        except CommandError as e:
            print(f"izumi: {e}", file=sys.stderr)
            return 2

        def render_one(d):
            print(f"{d['name']}  ({d['source']}{', chỉ đọc' if d['readonly'] else ''}"
                  f"{', XÓA' if d['destructive'] else ''})\n")
            print(d["description"] + "\n")
            print(json.dumps(d["input_schema"], ensure_ascii=False, indent=2))

        _out(c.to_dict(), a.json, render_one)
        return 0
    if target and target not in reg.services:
        print(f"izumi: không có dịch vụ hay lệnh '{target}'", file=sys.stderr)
        return 2
    cmds = cat.list(target, a.query)

    def render(_):
        for name, st in cat.status.items():
            if target and name != target:
                continue
            mark = {"live": "●", "cached": "◐", "missing": "○"}.get(st["state"], "?")
            extra = f"  ({st['error']})" if st.get("error") else ""
            print(f"{mark} {name:<10} {st['source']:<8} {st['state']:<7} {st['count']:>3} lệnh{extra}")
        print()
        for c in cmds:
            first = c.description.splitlines()[0] if c.description else ""
            flag = "" if c.documented else " [thiếu mô tả]"
            print(f"  {c.name:<34} {first[:90]}{flag}")
        print(f"\n{len(cmds)} lệnh. Xem schema: izumi commands <lệnh>. Chạy: izumi call <lệnh> --json '{{...}}'")

    _out({"services": cat.status, "commands": [c.to_dict() for c in cmds]}, a.json, render)
    return 0


def cmd_call(reg: Registry, a) -> int:
    from .commands import Catalog, CommandError

    args: dict = {}
    raw = a.args_json
    if raw == "-":
        raw = sys.stdin.read()
    if a.args_file:
        raw = open(a.args_file, encoding="utf-8").read()
    if raw:
        try:
            args = json.loads(raw)
        except json.JSONDecodeError as e:
            print(f"izumi: --json lỗi: {e}", file=sys.stderr)
            return 2
        if not isinstance(args, dict):
            print("izumi: tham số phải là object JSON", file=sys.stderr)
            return 2
    for kv in a.pairs:  # key=value; giá trị đọc như JSON nếu được (số, true, [..]), không thì là chuỗi
        k, sep, v = kv.partition("=")
        if not sep:
            print(f"izumi: '{kv}' phải có dạng tên=giá_trị", file=sys.stderr)
            return 2
        try:
            args[k] = json.loads(v)
        except json.JSONDecodeError:
            args[k] = v
    cat = Catalog(reg).load(refresh=False)
    try:
        try:
            cat.get(a.name)
        except CommandError:
            cat.load(refresh=True)  # lệnh mới thêm: đọc lại danh mục rồi thử lại
        result = cat.call(a.name, args, autostart=not a.no_start, timeout=a.timeout)
    except CommandError as e:
        print(json.dumps({"ok": False, "error": str(e)}, ensure_ascii=False, indent=2))
        return 1
    print(json.dumps(result, ensure_ascii=False, indent=2, default=str))
    return 0


def cmd_serve(reg: Registry, a) -> int:
    from .server import serve

    if a.up:
        _print_results(Supervisor(reg).start())
    return serve(reg, a.host, a.port, open_browser=a.open)


def cmd_mcp(reg: Registry, a) -> int:
    from .mcp_gateway import serve_stdio

    import os

    profile = a.profile or os.environ.get("IZUMI_MCP_PROFILE") or "full"
    reg.mcp_profile(profile)  # báo lỗi sớm nếu tên hồ sơ sai
    return serve_stdio(reg, profile=profile)


def cmd_gpu(reg: Registry, a) -> int:
    action = a.gpu_action or "status"
    if action == "status":
        res = gpu.status(reg)
        if a.json:
            print(json.dumps(res, ensure_ascii=False, indent=2))
        else:
            lease = res.get("lease")
            if lease:
                print(f"GPU: ĐANG BẬN — owner={lease.get('owner')} pid={lease.get('pid')}")
            else:
                print("GPU: TRỐNG")
        return 0
    if action == "acquire":
        res = gpu.acquire(reg, a.owner, pid=a.pid, ttl_s=a.ttl, wait_s=a.wait, force=a.force)
        print(json.dumps(res, ensure_ascii=False, indent=2) if a.json else (
            f"GPU: đã cấp cho {a.owner}" if res.get("ok") else f"GPU: từ chối ({res.get('error')})"
        ))
        return 0 if res.get("ok") else 1
    if action == "release":
        res = gpu.release(reg, owner=a.owner or None, force=a.force)
        print(json.dumps(res, ensure_ascii=False, indent=2) if a.json else (
            "GPU: đã giải phóng" if res.get("ok") else f"GPU: lỗi ({res.get('error')})"
        ))
        return 0 if res.get("ok") else 1
    return 2


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="izumi", description="Hub điều khiển hệ sinh thái OpenCut IMEJI")
    p.add_argument("--version", action="version", version=f"izumi {__version__}")
    p.add_argument("--json", action="store_true", help="in kết quả dạng JSON")
    sub = p.add_subparsers(dest="cmd", required=True)

    s = sub.add_parser("status", help="trạng thái các dịch vụ")
    s.add_argument("services", nargs="*")
    s.set_defaults(fn=cmd_status)

    s = sub.add_parser("up", help="bật dịch vụ (kèm phụ thuộc). Không ghi tên = tất cả")
    s.add_argument("services", nargs="*")
    s.add_argument("--no-deps", action="store_true", help="không bật phụ thuộc")
    s.add_argument("--no-wait", action="store_true", help="không chờ health check")
    s.set_defaults(fn=cmd_up)

    s = sub.add_parser("down", help="tắt dịch vụ do izumi bật (kèm dịch vụ phụ thuộc vào nó)")
    s.add_argument("services", nargs="*")
    s.add_argument("--only", action="store_true", help="chỉ tắt đúng dịch vụ đã ghi")
    s.set_defaults(fn=cmd_down)

    s = sub.add_parser("restart", help="khởi động lại dịch vụ")
    s.add_argument("services", nargs="+")
    s.set_defaults(fn=cmd_restart)

    s = sub.add_parser("logs", help="xem log dịch vụ")
    s.add_argument("service")
    s.add_argument("-n", "--lines", type=int, default=80)
    s.add_argument("-f", "--follow", action="store_true")
    s.set_defaults(fn=cmd_logs)

    s = sub.add_parser("doctor", help="kiểm tra môi trường cả hệ sinh thái")
    s.add_argument("--quick", action="store_true", help="bỏ qua kiểm module Python")
    s.set_defaults(fn=cmd_doctor)

    s = sub.add_parser("repos", help="git status / pull các repo")
    s.add_argument("action", nargs="?", choices=["status", "pull"], default="status")
    s.add_argument("--fetch", action="store_true", help="git fetch trước khi so sánh")
    s.set_defaults(fn=cmd_repos)

    s = sub.add_parser("capacity", help="sức chứa: dung lượng dữ liệu, ổ đĩa, số job so với ngưỡng")
    s.set_defaults(fn=cmd_capacity)

    s = sub.add_parser("link", help="tạo/sửa junction giữa các thư mục (ảnh IMEJI → OpenCut...)")
    s.add_argument("--status", action="store_true", help="chỉ xem trạng thái")
    s.add_argument("--all", action="store_true", help="tạo cả junction tùy chọn")
    s.add_argument("--dry-run", action="store_true", help="in việc sẽ làm, không tạo")
    s.set_defaults(fn=cmd_link)

    s = sub.add_parser("data", help="dữ liệu ngoài git cần mang theo khi chuyển máy, kèm dung lượng")
    s.add_argument("action", nargs="?", choices=["list", "seed"], default="list",
                   help="seed: chép dữ liệu từ bố cục repo riêng lẻ cũ vào repo gộp (không ghi đè)")
    s.add_argument("--no-size", action="store_true", help="không đo dung lượng")
    s.add_argument("--from", dest="source", help="seed: thư mục chứa repo cũ, ví dụ D:/AI")
    s.add_argument("--all", action="store_true", help="seed: chép cả mục tùy chọn (model tải lại được)")
    s.add_argument("--dry-run", action="store_true", help="seed: chỉ đếm, không chép")
    s.add_argument("--move", action="store_true",
                   help="seed: dời thay vì chép (dùng khi chuyển hẳn; tắt dịch vụ đang dùng file trước)")
    s.set_defaults(fn=cmd_data)

    s = sub.add_parser("setup", help="dựng máy mới: clone repo thiếu, (tùy chọn) cài thư viện, tạo junction")
    s.add_argument("--deps", action="store_true", help="cài thư viện từng repo (pip/bun/npm)")
    s.add_argument("--all", action="store_true", help="tạo cả junction tùy chọn")
    s.add_argument("--dry-run", action="store_true", help="in việc sẽ làm, không chạy")
    s.set_defaults(fn=cmd_setup)

    s = sub.add_parser("env", help="in biến môi trường dùng chung (*_URL) để dùng ngoài izumi")
    s.add_argument("--shell", choices=["powershell", "sh", "dotenv"], default="powershell")
    s.set_defaults(fn=cmd_env)

    s = sub.add_parser("lessons", help="vòng đời lessons/ của OpenCut: báo cáo, lưu trữ file trung gian, khôi phục")
    s.add_argument("action", nargs="?", choices=["report", "archive", "restore", "relocate"], default="report",
                   help="relocate: đổi đường dẫn tuyệt đối trong file .json của bài sau khi dời thư mục")
    s.add_argument("lessons", nargs="*", help="archive: chỉ các bài này; restore: bài cần khôi phục")
    s.add_argument("--root", help="thư mục lessons (mặc định <repo opencut>/lessons)")
    s.add_argument("--to", help="kho lưu trữ (mặc định izumi.json > lessons.archive)")
    s.add_argument("--days", type=float, default=14.0, help="chỉ lưu trữ bài có bản final cũ hơn số ngày này")
    s.add_argument("--apply", action="store_true", help="thực sự chuyển/ghi (không có cờ này: chỉ in kế hoạch)")
    s.add_argument("--old", help="relocate: thư mục gốc cũ, ví dụ D:\\AI\\OPENCUT")
    s.add_argument("--new", help="relocate: thư mục gốc mới, ví dụ D:\\AI\\izumi-studio\\apps\\opencut")
    s.add_argument("--backup", help="relocate: nơi chép bản gốc (mặc định <lessons>/../.izumi-relocate-backup)")
    s.add_argument("--db", action="append", help="relocate: sửa cả DB SQLite này (ví dụ workspace/opencut.db); lặp được")
    s.set_defaults(fn=cmd_lessons)

    s = sub.add_parser("contracts", help="đối chiếu registry với code thật (cổng, health, MCP, biến *_URL)")
    s.add_argument("--quick", action="store_true", help="không quét toàn bộ code tìm biến/địa chỉ ghi cứng")
    s.add_argument("-v", "--verbose", action="store_true", help="in cả mục khớp")
    s.set_defaults(fn=cmd_contracts)

    s_gpu = sub.add_parser("gpu", help="điều phối khóa GPU/VRAM tập trung (status | acquire | release)")
    s_gpu.add_argument("gpu_action", nargs="?", default="status", choices=["status", "acquire", "release"])
    s_gpu.add_argument("owner", nargs="?", default="", help="chủ sở hữu GPU (qwen, imeji_v2, blender, render)")
    s_gpu.add_argument("--wait", type=float, default=gpu.DEFAULT_WAIT_S, help="thời gian chờ tối đa (giây, mặc định 120)")
    s_gpu.add_argument("--ttl", type=float, default=gpu.DEFAULT_TTL_S, help="thời hạn lease tự hủy (giây, mặc định 600)")
    s_gpu.add_argument("--pid", type=int, default=None, help="PID tiến trình giữ GPU để tự thu hồi nếu crash")
    s_gpu.add_argument("--force", action="store_true", help="ép chiếm hoặc giải phóng lease hiện tại")
    s_gpu.set_defaults(fn=cmd_gpu)

    s = sub.add_parser("mcp-config", help="sinh .mcp.json (Claude Code) trỏ vào MCP gateway izumi")
    s.add_argument("--profile", default="full", help="hồ sơ công cụ: full, video, exam, assets, ops")
    s.add_argument("--write", nargs="?", const="", default=None,
                   help="ghi file (mặc định <repo gộp>/.mcp.json); không có cờ này thì in ra")
    s.add_argument("--force", action="store_true", help="ghi đè file đã có")
    s.set_defaults(fn=cmd_mcp_config)

    s = sub.add_parser("commands", help="danh mục lệnh của mọi dịch vụ (tự gom từ OpenAPI/MCP của dịch vụ)")
    s.add_argument("target", nargs="?", help="tên dịch vụ (lọc) hoặc tên lệnh (xem schema đầy đủ)")
    s.add_argument("-q", "--query", help="tìm theo từ khóa trong tên hoặc mô tả")
    s.add_argument("--cached", action="store_true", help="chỉ dùng bản nhớ, không hỏi dịch vụ")
    s.add_argument("--start", action="store_true", help="bật dịch vụ đang tắt để đọc danh mục")
    s.add_argument("--markdown", action="store_true", help="in bảng Markdown")
    s.add_argument("--write-skill", action="store_true",
                   help="cập nhật bảng lệnh trong skill soan-bai-video (SKILL.md) của OpenCut")
    s.set_defaults(fn=cmd_commands)

    s = sub.add_parser("call", help="chạy một lệnh trong danh mục, in kết quả JSON (headless, cho AI và script)")
    s.add_argument("name", help="tên lệnh, ví dụ imeji_v2.generate_sfx")
    s.add_argument("pairs", nargs="*", help="tham số dạng tên=giá_trị (giá trị đọc như JSON nếu được)")
    s.add_argument("--json", dest="args_json", help="tham số dạng object JSON; '-' để đọc từ stdin")
    s.add_argument("--file", dest="args_file", help="đọc tham số từ file JSON")
    s.add_argument("--no-start", action="store_true", help="không tự bật dịch vụ đang tắt")
    s.add_argument("--timeout", type=float, default=600.0, help="giây chờ tối đa (mặc định 600)")
    s.set_defaults(fn=cmd_call)

    s = sub.add_parser("config", help="xem cấu hình hoặc tạo izumi.json")
    s.add_argument("action", nargs="?", choices=["show", "init"], default="show")
    s.add_argument("--force", action="store_true")
    s.set_defaults(fn=cmd_config)

    s = sub.add_parser("serve", help="mở dashboard tổng (mặc định http://127.0.0.1:8700)")
    s.add_argument("--host")
    s.add_argument("--port", type=int)
    s.add_argument("--open", action="store_true", help="mở trình duyệt")
    s.add_argument("--up", action="store_true", help="bật mọi dịch vụ trước")
    s.set_defaults(fn=cmd_serve)

    s = sub.add_parser("mcp", help="MCP gateway (stdio) cho Claude Desktop / Claude Code")
    s.add_argument("--profile", help="hồ sơ công cụ: full (mặc định), video, exam, assets, ops (izumi.json > mcp.profiles)")
    s.set_defaults(fn=cmd_mcp)
    return p


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):  # cửa sổ Windows dùng cp1252/cp932: in tiếng Việt sẽ lỗi
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")  # type: ignore[attr-defined]
        except (AttributeError, ValueError):
            pass
    a = build_parser().parse_args(argv)
    try:
        reg = Registry.load()
        return a.fn(reg, a)
    except (RegistryError, SupervisorError) as e:
        print(f"izumi: {e}", file=sys.stderr)
        return 2
