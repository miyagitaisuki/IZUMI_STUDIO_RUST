"""Ghi "công thức" vislib (Chặng 4 · 4.2): `visuals.ops.json` và bộ phát lại Python.

Bật bằng biến môi trường (xem `__init__.py`); khi tắt, module này không được import và đường chạy không đổi.
- `IZUMI_RECORD_OPS=1`: ghi `<bài>.visuals.ops.json` cạnh `visuals.json`.
- `IZUMI_RECORD_OPS=<đường dẫn .json>`: ghi đúng file đó.
- `IZUMI_RECORD_OPS_STRICT=1`: lỗi nội bộ của recorder dừng ngay (công cụ sinh golden dùng chế độ này).

Bất biến: recorder không đổi đối số, kết quả, hay đầu ra của hàm gốc; mọi mã hoá chỉ đọc.
`replay` là công cụ kiểm: phát lại từng op, so kết quả và băm file đầu ra. Không nối vào `4_build.py`.

Chỉ dùng thư viện chuẩn (quy tắc 4 và 6 trong CLAUDE.md).
"""

from __future__ import annotations

import atexit
import functools
import hashlib
import importlib
import json
import math
import os
import runpy
import sys
from pathlib import Path
from typing import Any, Callable

SCHEMA = "izumi.vislib.ops/1"
OP_KINDS = ("ctor", "call", "prop", "patch", "global_patch")

# Hàm cấp package được ghi (đọc từ namespace của `scripts.vislib`, nơi script bài lấy qua `import *`).
RECORDED_FUNCS = (
    "cards", "chalk", "chalkboard", "chart", "compare", "doc", "drills", "email", "grammar",
    "image_scene", "kaiwa", "reveal_rows", "title_card", "short", "resolve_sprite", "cast",
    "bg_for_outfit", "izumi_prefix",
)
# Phương thức được ghi: (tên lớp trong package, tên phương thức).
RECORDED_METHODS = (
    ("Lesson", ("vn", "practice", "dialogue", "conv", "custom_scene", "intro", "outro",
                "check", "compile", "save", "N", "E")),
    ("AudioManifest", ("at", "span", "utterance", "word", "track")),
    ("VoiceoverTracker", ("point_at_text", "point_at_bookmark", "time_of_bookmark",
                          "time_until_bookmark", "get_remaining_duration")),
    ("TimePoint", ("relative_to",)),
    ("TimeAnchor", ("with_trigger",)),
)
# Op có ghi file đầu ra: sau mỗi op như vậy, băm lại các `*.json` cấp cao nhất của bài.
OUTPUT_NAMES = frozenset({"Lesson.save", "Lesson.intro", "Lesson.outro", "short"})
# Biến toàn cục (dict) của presets mà bài có thể sửa (vd `CAST["ふみ"] = ...`).
GLOBAL_DICTS = ("CAST", "WHO", "OUTFIT_DEFAULT_BG")
ENV_KEYS = ("OPENCUT_SHORT", "IMEJI_BG_DIR")
_PKG = __name__.rsplit(".", 1)[0]


class RecorderError(RuntimeError):
    """Không mã hoá được một giá trị, hoặc recorder gặp lỗi nội bộ (strict: dừng ngay)."""


class ReplayMismatch(RuntimeError):
    """Phát lại lệch so với bản ghi; thông điệp nêu op đầu tiên lệch."""


def _sha(path: Path) -> str:
    """Băm nội dung với CRLF đổi thành LF: checkout Windows (autocrlf) và Linux CI cho cùng một băm."""
    return hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def _package_sha() -> str:
    """Băm mã nguồn `scripts/vislib/*.py`: ghi vào ops để biết phiên bản vislib đã sinh ra nó."""
    h = hashlib.sha256()
    for p in sorted(Path(__file__).resolve().parent.glob("*.py")):
        h.update(p.name.encode("utf-8"))
        h.update(p.read_bytes().replace(b"\r\n", b"\n"))
    return h.hexdigest()


def _is_trackable(value: Any) -> bool:
    return not isinstance(value, (str, int, float, bool, tuple, type(None)))


def _esc(key: str) -> str:
    return str(key).replace("~", "~0").replace("/", "~1")


def _unesc(part: str) -> str:
    return part.replace("~1", "/").replace("~0", "~")


def _diff(old: Any, new: Any, path: str, out: list[dict[str, Any]]) -> None:
    """Sinh các thao tác `replace` (kiểu JSON Pointer) đưa `old` thành `new`.

    Khác kiểu (vd `True` vs `1`) hoặc đổi thứ tự khoá của dict thì thay cả nút: giữ đúng thứ tự khi ghi JSON.
    """
    if type(old) is not type(new):
        out.append({"op": "replace", "path": path, "value": new})
        return
    if isinstance(old, dict):
        if list(old) != list(new):
            out.append({"op": "replace", "path": path, "value": new})
            return
        for key in old:
            _diff(old[key], new[key], f"{path}/{_esc(key)}", out)
        return
    if isinstance(old, list):
        if len(old) != len(new):
            out.append({"op": "replace", "path": path, "value": new})
            return
        for i, (a, b) in enumerate(zip(old, new)):
            _diff(a, b, f"{path}/{i}", out)
        return
    if old != new:
        out.append({"op": "replace", "path": path, "value": new})


class _Codec:
    """Mã hoá/giải mã giá trị Python sang JSON có thẻ `$`. Dùng chung cho ghi và phát lại."""

    def __init__(self, work: str = "") -> None:
        # id(obj) -> (opid, obj): giữ tham chiếu mạnh để id không bị tái dùng.
        self.reg: dict[int, tuple[int, Any]] = {}
        # opid -> đối tượng đã tạo ra bởi op đó (phía giải mã dùng để tra `$ref`).
        self.byid: dict[int, Any] = {}
        self.work = work
        # Thư mục bài (tuyệt đối). Chuỗi nằm dưới đây được ghi tương đối để phát lại ở thư mục khác vẫn khớp.
        self.root = ""

    def ref_of(self, value: Any) -> int | None:
        hit = self.reg.get(id(value))
        return hit[0] if hit is not None and hit[1] is value else None

    def enc(self, value: Any, top: bool = False) -> Any:
        if isinstance(value, str):
            if self.root and value.startswith(self.root + os.sep):
                return {"$lesson_path": value[len(self.root) + 1:]}
            return value
        if value is None or isinstance(value, bool):
            return value
        if isinstance(value, int):
            return int(value)
        if isinstance(value, float):
            if not math.isfinite(value):
                raise RecorderError(f"số không hữu hạn: {value!r}")
            return value
        if not top:
            ref = self.ref_of(value)
            if ref is not None:
                return {"$ref": ref}
        if isinstance(value, tuple):
            return {"$tuple": [self.enc(x) for x in value]}
        if isinstance(value, list):
            return [self.enc(x) for x in value]
        if isinstance(value, dict):
            if all(isinstance(k, str) for k in value):
                if any(k.startswith("$") for k in value):
                    return {"$lit": {k: self.enc(x) for k, x in value.items()}}
                return {k: self.enc(x) for k, x in value.items()}
            return {"$dict": [[self.enc(k), self.enc(x)] for k, x in value.items()]}
        raise RecorderError(f"không mã hoá được kiểu {type(value).__qualname__}")

    def dec(self, value: Any) -> Any:
        if isinstance(value, list):
            return [self.dec(x) for x in value]
        if isinstance(value, dict):
            if len(value) == 1:
                key, body = next(iter(value.items()))
                if key == "$ref":
                    return self.byid[body]
                if key == "$tuple":
                    return tuple(self.dec(x) for x in body)
                if key == "$dict":
                    return {self.dec(a): self.dec(b) for a, b in body}
                if key == "$lit":
                    return {k: self.dec(x) for k, x in body.items()}
                if key == "$lesson_file":
                    return os.path.join(self.work, body[0], body[1])
                if key == "$lesson_path":
                    return os.path.join(self.root, body)
            return {k: self.dec(x) for k, x in value.items()}
        return value

    def result(self, value: Any, opid: int) -> Any:
        """Mã hoá kết quả của op `opid`; đối tượng mới được đăng ký để op sau tham chiếu bằng `$ref`."""
        if not _is_trackable(value) or self.ref_of(value) is not None:
            return self.enc(value)
        if isinstance(value, (dict, list)):
            encoded = self.enc(value, top=True)
        else:
            encoded = {"$opaque": type(value).__qualname__}
        self.reg[id(value)] = (opid, value)
        self.byid[opid] = value
        return encoded


def _apply(target: Any, patch: list[dict[str, Any]], codec: _Codec) -> None:
    """Áp các thao tác `replace` lên `target` tại chỗ (giữ nguyên danh tính đối tượng)."""
    for item in patch:
        value = codec.dec(item["value"])
        path = item["path"]
        if path == "":
            if isinstance(target, dict):
                target.clear()
                target.update(value)
            else:
                target[:] = value
            continue
        parts = [_unesc(p) for p in path.split("/")[1:]]
        parent = target
        for part in parts[:-1]:
            parent = parent[int(part)] if isinstance(parent, list) else parent[part]
        last = parts[-1]
        if isinstance(parent, list):
            parent[int(last)] = value
        else:
            parent[last] = value


class _Recorder(_Codec):
    def __init__(self, target: str, strict: bool) -> None:
        super().__init__()
        from . import presets  # noqa: PLC0415 - chỉ cần khi bật ghi

        self._presets = presets
        self.target = target
        self.strict = strict
        self.ops: list[dict[str, Any]] = []
        self.next_id = 1
        self.snaps: dict[int, tuple[str, Any]] = {}  # opid -> (văn bản JSON, giá trị đã mã hoá)
        self.gsnaps: dict[str, tuple[str, Any]] = {}
        self.depth = 0
        self.issues: list[str] = []
        self.raised: str | None = None
        self.done = False
        self.lesson_dir: Path | None = None
        self.lesson_name = ""
        self.lesson_file = ""
        self.inputs: list[dict[str, str]] = []
        self.outputs: dict[str, int] = {}
        self.env = {k: os.environ.get(k) for k in ENV_KEYS}
        self.vislib_sha = _package_sha()
        for name in GLOBAL_DICTS:
            self.gsnaps[name] = self._snap_global(name)

    # --- tiện ích -------------------------------------------------------------------------
    def _fail(self, msg: str) -> None:
        if self.strict:
            raise RecorderError(msg)
        if msg not in self.issues:
            self.issues.append(msg)

    def _reserve(self) -> int:
        opid = self.next_id
        self.next_id += 1
        return opid

    def _tracked(self) -> list[tuple[int, Any]]:
        pairs = [(opid, obj) for opid, obj in self.reg.values() if isinstance(obj, (dict, list))]
        return sorted(pairs, key=lambda t: t[0])

    def _snap_global(self, name: str) -> tuple[str, Any]:
        now = self.enc(getattr(self._presets, name), top=True)
        return json.dumps(now, ensure_ascii=False), now

    def _json_hashes(self) -> dict[str, str]:
        if self.lesson_dir is None or not self.lesson_dir.is_dir():
            return {}
        return {p.name: _sha(p) for p in sorted(self.lesson_dir.iterdir())
                if p.is_file() and p.suffix == ".json"}

    def _take_inputs(self, file_arg: str) -> None:
        d = Path(file_arg).parent
        self.lesson_dir = d
        self.lesson_name = d.name
        self.lesson_file = Path(file_arg).name
        self.root = os.path.dirname(os.path.abspath(file_arg))  # giống `Lesson.dir`
        items: list[dict[str, str]] = []
        for sub in (None, "custom_scenes", "textts"):
            base = d if sub is None else d / sub
            if not base.is_dir():
                continue
            for p in sorted(base.iterdir()):
                if p.is_file():
                    items.append({"path": p.relative_to(d).as_posix(), "sha256": _sha(p)})
        self.inputs = items

    # --- đồng bộ trạng thái ---------------------------------------------------------------
    def sync(self, emit: bool) -> None:
        """So snapshot với trạng thái hiện tại. Khi `emit`, sửa do script gây ra (giữa hai op) thành op ghi."""
        for opid, obj in self._tracked():
            try:
                now = self.enc(obj, top=True)
            except Exception as exc:  # noqa: BLE001 - recorder không được làm hỏng bài
                self._fail(f"op {opid}: {exc}")
                continue
            text = json.dumps(now, ensure_ascii=False)
            old = self.snaps.get(opid)
            if emit and old is not None and old[0] != text:
                patch: list[dict[str, Any]] = []
                _diff(old[1], now, "", patch)
                self.ops.append({"id": self._reserve(), "kind": "patch",
                                 "target": {"$ref": opid}, "patch": patch})
            self.snaps[opid] = (text, now)
        for name in GLOBAL_DICTS:
            try:
                now = self.enc(getattr(self._presets, name), top=True)
            except Exception as exc:  # noqa: BLE001
                self._fail(f"{name}: {exc}")
                continue
            text = json.dumps(now, ensure_ascii=False)
            old = self.gsnaps.get(name)
            if emit and old is not None and old[0] != text:
                patch = []
                _diff(old[1], now, "", patch)
                self.ops.append({"id": self._reserve(), "kind": "global_patch",
                                 "module": self._presets.__name__, "name": name, "patch": patch})
            self.gsnaps[name] = (text, now)

    # --- ghi một lời gọi ------------------------------------------------------------------
    def run(self, qual: str, kind: str, fn: Callable[..., Any], args: tuple, kwargs: dict) -> Any:
        self.depth += 1
        try:
            return self._call(qual, kind, fn, args, kwargs)
        finally:
            self.depth -= 1

    def _call(self, qual: str, kind: str, fn: Callable[..., Any], args: tuple, kwargs: dict) -> Any:
        if kind == "ctor" and self.lesson_dir is None:
            self._take_inputs(args[1])
        self.sync(emit=True)
        is_out = qual.split(":", 1)[1] in OUTPUT_NAMES
        before = self._json_hashes() if is_out else None
        try:
            if kind == "ctor":
                enc_args = [{"$lesson_file": [self.lesson_name, self.lesson_file]}]
                enc_args += [self.enc(a) for a in args[2:]]
            else:
                enc_args = [self.enc(a) for a in args]
            enc_kwargs = {k: self.enc(v) for k, v in kwargs.items()}
        except Exception as exc:  # noqa: BLE001
            self._fail(f"{qual}: {exc}")
            result = fn(*args, **kwargs)
            self.sync(emit=False)
            return result

        opid = self._reserve()
        try:
            result = fn(*args, **kwargs)
        except BaseException as exc:
            self.ops.append({"id": opid, "kind": kind, "fn": qual, "args": enc_args,
                             "kwargs": enc_kwargs, "raises": type(exc).__name__})
            self._after(opid, is_out, before)
            raise
        value = args[0] if kind == "ctor" else result
        try:
            enc_res = self.result(value, opid)
        except Exception as exc:  # noqa: BLE001
            self._fail(f"{qual}: kết quả: {exc}")
            enc_res = {"$unsupported": str(exc)}
        self.ops.append({"id": opid, "kind": kind, "fn": qual, "args": enc_args,
                         "kwargs": enc_kwargs, "result": enc_res})
        self._after(opid, is_out, before)
        return result

    def prop(self, qual: str, fget: Callable[[Any], Any], obj: Any) -> Any:
        """Thuộc tính `Lesson.audio`: chỉ ghi op khi giá trị chưa được đăng ký (tránh op thừa)."""
        self.depth += 1
        try:
            self.sync(emit=True)
            value = fget(obj)
            if self.ref_of(value) is None:
                opid = self._reserve()
                try:
                    enc_args = [self.enc(obj)]
                    enc_res = self.result(value, opid)
                    self.ops.append({"id": opid, "kind": "prop", "fn": qual,
                                     "args": enc_args, "kwargs": {}, "result": enc_res})
                except Exception as exc:  # noqa: BLE001
                    self._fail(f"{qual}: {exc}")
            self.sync(emit=False)
            return value
        finally:
            self.depth -= 1

    def _after(self, opid: int, is_out: bool, before: dict[str, str] | None) -> None:
        if is_out and before is not None:
            after = self._json_hashes()
            for name, digest in after.items():
                if before.get(name) != digest:
                    self.outputs[name] = opid
        self.sync(emit=False)

    # --- kết thúc -------------------------------------------------------------------------
    def finalize(self, raised: BaseException | None) -> None:
        if self.done:
            return
        self.done = True
        if raised is not None:
            self.raised = type(raised).__name__
        if not self.target:
            return
        if self.lesson_dir is None:
            self._fail("không có Lesson(...) nào được tạo")
            name, file_name = "unknown", "make_visuals.py"
            base = Path.cwd()
        else:
            name, file_name = self.lesson_name, self.lesson_file
            base = self.lesson_dir
        if self.target == "1":
            path = base / f"{name}.visuals.ops.json"
        elif self.target.endswith(".json"):
            path = Path(self.target)
        else:
            path = Path(self.target) / f"{name}.visuals.ops.json"
        outs = []
        for out_name in sorted(self.outputs):
            p = base / out_name
            if p.is_file():
                outs.append({"path": out_name, "sha256": _sha(p), "op": self.outputs[out_name]})
        doc = {
            "schema": SCHEMA,
            "recorder": {"vislib_sha256": self.vislib_sha, "python": sys.version.split()[0]},
            "lesson": {"name": name, "file": file_name},
            "env": self.env,
            "inputs": self.inputs,
            "ops": self.ops,
            "outputs": outs,
            "raised": self.raised,
            "complete": not self.issues,
            "issues": self.issues,
        }
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = Path(str(path) + ".tmp")
        tmp.write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
        os.replace(tmp, path)


_STATE: _Recorder | None = None


def _wrap(fn: Callable[..., Any], kind: str = "call", name: str | None = None) -> Callable[..., Any]:
    qual = name or f"{fn.__module__}:{fn.__qualname__}"

    @functools.wraps(fn)
    def wrapper(*args: Any, **kwargs: Any) -> Any:
        rec = _STATE
        if rec is None or rec.depth > 0:
            return fn(*args, **kwargs)
        return rec.run(qual, kind, fn, args, kwargs)

    return wrapper


def _wrap_prop(prop: property) -> property:
    fget = prop.fget
    qual = f"{fget.__module__}:{fget.__qualname__}"

    @functools.wraps(fget)
    def getter(self: Any) -> Any:
        rec = _STATE
        if rec is None or rec.depth > 0:
            return fget(self)
        return rec.prop(qual, fget, self)

    return property(getter, doc=prop.__doc__)


def _atexit() -> None:
    if _STATE is not None:
        _STATE.finalize(None)


def install(pkg: dict[str, Any]) -> None:
    """Gắn wrapper vào namespace của package `scripts.vislib` (gọi từ `__init__`, khi đã bật biến môi trường)."""
    global _STATE
    _STATE = _Recorder(os.environ.get("IZUMI_RECORD_OPS", ""),
                       os.environ.get("IZUMI_RECORD_OPS_STRICT") == "1")
    for name in RECORDED_FUNCS:
        pkg[name] = _wrap(pkg[name])
    for cls_name, methods in RECORDED_METHODS:
        cls = pkg[cls_name]
        for method in methods:
            setattr(cls, method, _wrap(cls.__dict__[method]))
    lesson = pkg["Lesson"]
    lesson.__init__ = _wrap(lesson.__dict__["__init__"], kind="ctor",
                            name=f"{lesson.__module__}:Lesson")
    lesson.audio = _wrap_prop(lesson.__dict__["audio"])
    atexit.register(_atexit)


# --- phát lại ----------------------------------------------------------------------------
def _resolve(qual: str) -> Any:
    mod_name, attr = qual.split(":", 1)
    obj: Any = importlib.import_module(mod_name)
    for part in attr.split("."):
        obj = getattr(obj, part)
    return obj


def _replay_op(op: dict[str, Any], codec: _Codec) -> None:
    opid = op["id"]
    kind = op["kind"]
    if kind == "patch":
        _apply(codec.byid[op["target"]["$ref"]], op["patch"], codec)
        return
    if kind == "global_patch":
        target = getattr(importlib.import_module(op["module"]), op["name"])
        _apply(target, op["patch"], codec)
        return
    args = [codec.dec(a) for a in op["args"]]
    kwargs = {k: codec.dec(v) for k, v in op["kwargs"].items()}
    expected = op.get("raises")
    try:
        if kind == "prop":
            res = getattr(args[0], op["fn"].split(".")[-1])
        else:
            res = _resolve(op["fn"])(*args, **kwargs)
    except Exception as exc:  # noqa: BLE001 - so khớp kiểu lỗi với bản ghi
        if expected == type(exc).__name__:
            return
        raise ReplayMismatch(f"op {opid} ({op['fn']}) lỗi {type(exc).__name__}: {exc}") from exc
    if expected is not None:
        raise ReplayMismatch(f"op {opid} ({op['fn']}) phải lỗi {expected} nhưng không lỗi")
    got = codec.result(res, opid)
    if got != op.get("result"):
        raise ReplayMismatch(f"op {opid} ({op['fn']}): kết quả khác bản ghi")


def replay(ops_path: str | Path, work_root: str | Path) -> dict[str, Any]:
    """Phát lại `ops_path`; bài nằm ở `work_root/<tên>/` (đã được chép sẵn đầu vào). Không đổi file gốc."""
    doc = json.loads(Path(ops_path).read_text(encoding="utf-8"))
    if doc.get("schema") != SCHEMA:
        raise ValueError(f"schema không khớp: {doc.get('schema')!r}")
    for key, value in doc["env"].items():
        if value is None:
            os.environ.pop(key, None)
        else:
            os.environ[key] = value
    name = doc["lesson"]["name"]
    base = Path(work_root) / name
    report: dict[str, Any] = {"lesson": name, "ops": 0, "mismatch": None, "outputs": [], "ok": False}
    codec = _Codec(str(work_root))
    codec.root = os.path.abspath(str(base))
    try:
        for op in doc["ops"]:
            _replay_op(op, codec)
            report["ops"] += 1
    except ReplayMismatch as exc:
        report["mismatch"] = str(exc)
        return report
    for out in doc["outputs"]:
        p = base / out["path"]
        actual = _sha(p) if p.is_file() else None
        report["outputs"].append({"path": out["path"], "expected": out["sha256"],
                                  "actual": actual, "ok": actual == out["sha256"]})
    report["ok"] = all(o["ok"] for o in report["outputs"])
    return report


# --- dòng lệnh: `python -c "...r.main(sys.argv[1:])" run <script>` hoặc `replay <ops> <work>` ---
def _run_script(script: str) -> int:
    rec = _STATE
    if rec is None:
        print("chưa bật ghi: đặt IZUMI_RECORD_OPS trước khi import scripts.vislib", file=sys.stderr)
        return 2
    path = os.path.abspath(script)
    sys.path.insert(0, os.path.dirname(path))
    raised: BaseException | None = None
    try:
        runpy.run_path(path, run_name="__main__")
    except SystemExit as exc:
        raised = exc
    except BaseException as exc:  # noqa: BLE001
        raised = exc
    rec.finalize(raised)
    if raised is None:
        return 0
    if isinstance(raised, SystemExit):
        return 0 if raised.code in (None, 0) else 1
    print(f"{type(raised).__name__}: {raised}", file=sys.stderr)
    return 1


def main(argv: list[str]) -> int:
    if len(argv) == 2 and argv[0] == "run":
        return _run_script(argv[1])
    if len(argv) == 3 and argv[0] == "replay":
        import contextlib  # noqa: PLC0415
        import io  # noqa: PLC0415

        with contextlib.redirect_stdout(io.StringIO()):  # `save` in ra dòng tóm tắt; báo cáo JSON là đầu ra duy nhất
            report = replay(argv[1], argv[2])
        print(json.dumps(report, ensure_ascii=False, indent=1))
        return 0 if report["ok"] else 1
    print("dùng: recorder run <make_visuals.py> | recorder replay <ops.json> <thư_mục_làm_việc>",
          file=sys.stderr)
    return 2
