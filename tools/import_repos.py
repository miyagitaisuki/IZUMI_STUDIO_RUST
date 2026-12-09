"""Nhập lịch sử các repo cũ vào repo gộp izumi-studio, chạy lại được nhiều lần.

Chỉ dùng thư viện chuẩn Python và git (fast-export / fast-import), không cần git-filter-repo.

    python tools/import_repos.py            nhập/đồng bộ mọi repo trong REPOS
    python tools/import_repos.py opencut    chỉ một repo
    python tools/import_repos.py --dry-run  in kế hoạch, không ghi gì

Mỗi repo nguồn:
  1. `git fast-export` nhánh `ref` của repo nguồn (chỉ đọc, không đụng thư mục làm việc nguồn).
  2. Viết lại luồng: mọi đường dẫn thêm tiền tố `prefix/`; bỏ file khớp `exclude`;
     tag đổi tên thành `<tên>/<tag>`; nhánh thành `refs/heads/import/<tên>`.
  3. `git fast-import` vào repo này. Kết quả có tính tất định: cùng đầu vào cho cùng mã commit,
     nên lần chạy sau chỉ nối thêm commit mới của repo nguồn.
  4. `git merge import/<tên>` vào nhánh hiện tại (lần đầu kèm --allow-unrelated-histories).

Không sửa trong thư mục `prefix/` ở repo gộp cho đến ngày chuyển hẳn (cutover), để merge luôn sạch.
"""
from __future__ import annotations

import fnmatch
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AI = Path(os.environ.get("AI_ROOT", "D:/AI"))

BINARY = ["*.png", "*.webp", "*.jpg", "*.jpeg", "*.gif", "*.mp4", "*.webm", "*.mov", "*.psd",
          "*.wav", "*.mp3", "*.ogg"]

# name: nguồn, nhánh, thư mục đích, mẫu loại khỏi lịch sử (so với đường dẫn gốc trong repo nguồn)
REPOS: dict[str, dict] = {
    "line_cut": {"src": AI / "LINE_OPEN/line_cut", "ref": "main", "prefix": "packages/line_cut"},
}
# Đã chuyển hẳn sang repo này ngày 2026-11-25 (docs/archive/CUTOVER-2026-11.md), sửa trực tiếp, không nhập lại:
#   textts   D:\AI\ttts\textts (main) đóng băng ở c456fe6 -> services/textts/
#   opencut  D:\AI\OPENCUT (feat/architecture-audit) đóng băng ở f52981b1 -> apps/opencut/
#   imeji    D:\AI\IMEJI (main) đóng băng ở eb8eb2f -> services/imeji/ (ảnh assets/ lọc khỏi lịch sử)
# izumi (D:\AI\IMEJI_IZUMI -> hub/) đã chuyển hẳn sang repo này ngày 2026-11-25 (P0): sửa trực tiếp trong
# hub/, không nhập lại. Repo IMEJI_IZUMI cũ đóng băng ở commit 01ab5b4.

_QUOTED = re.compile(rb'^"((?:[^"\\]|\\.)*)"')


def git(*args: str, cwd: Path = ROOT, **kw) -> subprocess.CompletedProcess:
    return subprocess.run(["git", *args], cwd=cwd, check=True, **kw)


def _unquote(raw: bytes) -> bytes:
    """Giải chuỗi C-style của git ("a\\303\\251") ra bytes."""
    out, i = bytearray(), 0
    esc = {b"n": b"\n", b"t": b"\t", b'"': b'"', b"\\": b"\\", b"a": b"\a", b"b": b"\b",
           b"f": b"\f", b"r": b"\r", b"v": b"\v"}
    while i < len(raw):
        c = raw[i:i + 1]
        if c == b"\\":
            nxt = raw[i + 1:i + 2]
            if nxt.isdigit():
                out.append(int(raw[i + 1:i + 4], 8))
                i += 4
                continue
            out += esc.get(nxt, nxt)
            i += 2
            continue
        out += c
        i += 1
    return bytes(out)


def _quote(path: bytes) -> bytes:
    if not any(b < 0x20 or b in (0x22, 0x5C) or b >= 0x80 for b in path) and not path.startswith(b" "):
        return path
    s = bytearray(b'"')
    for b in path:
        if b in (0x22, 0x5C):
            s += b"\\" + bytes([b])
        elif b < 0x20 or b >= 0x80:
            s += b"\\%03o" % b
        else:
            s.append(b)
    return bytes(s + b'"')


def _split_path(rest: bytes) -> tuple[bytes, bytes]:
    """Tách đường dẫn đầu tiên (có thể có ngoặc kép) khỏi phần còn lại."""
    m = _QUOTED.match(rest)
    if m:
        return _unquote(m.group(1)), rest[m.end():].lstrip(b" ")
    if b" " in rest:  # chỉ xảy ra với R/C (hai đường dẫn); M/D lấy cả dòng
        a, b = rest.split(b" ", 1)
        return a, b
    return rest, b""


class Rewriter:
    def __init__(self, name: str, prefix: str, exclude: list[str]):
        self.name = name.encode()
        self.prefix = prefix.strip("/").encode() + b"/"
        self.exclude = exclude
        self.dropped = 0

    def excluded(self, path: bytes) -> bool:
        if b":" in path:  # rác kiểu "x.png:Zone.Identifier" (WSL); Windows không cho phép tên có ':'
            return True
        p = path.decode("utf-8", "surrogateescape")
        return any(fnmatch.fnmatchcase(p, pat) for pat in self.exclude)

    def p(self, path: bytes) -> bytes:
        return _quote(self.prefix + path)

    def ref(self, ref: bytes) -> bytes:
        if ref.startswith(b"refs/tags/"):
            return b"refs/tags/" + self.name + b"/" + ref[len(b"refs/tags/"):]
        if ref.startswith(b"refs/heads/"):
            return b"refs/heads/import/" + self.name
        return ref

    def line(self, line: bytes) -> bytes | None:
        body = line.rstrip(b"\n")
        if body.startswith(b"M "):
            mode, dataref, path = body[2:].split(b" ", 2)
            path = _split_path(path)[0] if path.startswith(b'"') else path
            if self.excluded(path):
                self.dropped += 1
                return None
            return b"M %s %s %s\n" % (mode, dataref, self.p(path))
        if body.startswith(b"D "):
            path = body[2:]
            path = _split_path(path)[0] if path.startswith(b'"') else path
            return b"D %s\n" % self.p(path)
        if body.startswith((b"R ", b"C ")):
            src, dst = _split_path(body[2:])
            dst = _split_path(dst)[0] if dst.startswith(b'"') else dst
            if self.excluded(src) or self.excluded(dst):
                return None
            return b"%s %s %s\n" % (body[:1], self.p(src), self.p(dst))
        if body.startswith((b"commit ", b"reset ")):
            cmd, ref = body.split(b" ", 1)
            return b"%s %s\n" % (cmd, self.ref(ref))
        if body.startswith(b"tag "):
            return b"tag " + self.name + b"/" + body[4:] + b"\n"
        return line


def rewrite(stream, out, rw: Rewriter) -> None:
    while True:
        line = stream.readline()
        if not line:
            break
        if line.startswith(b"data "):
            out.write(line)
            n = int(line[5:].strip())
            remaining = n
            while remaining:
                chunk = stream.read(min(remaining, 1 << 20))
                if not chunk:
                    raise RuntimeError("luồng fast-export bị cắt giữa chừng")
                out.write(chunk)
                remaining -= len(chunk)
            continue
        new = rw.line(line)
        if new is not None:
            out.write(new)


def import_repo(name: str, cfg: dict, dry: bool) -> None:
    src: Path = cfg["src"]
    ref = cfg["ref"]
    print(f"== {name}: {src} [{ref}] -> {cfg['prefix']}/")
    if dry:
        return
    tags = git("tag", "--merged", ref, cwd=src, capture_output=True, text=True).stdout.split()
    export = subprocess.Popen(
        ["git", "fast-export", "--signed-tags=strip", "--signed-commits=strip",
         "--tag-of-filtered-object=rewrite", "--reencode=yes", ref, *(f"refs/tags/{t}" for t in tags)],
        cwd=src, stdout=subprocess.PIPE)
    imp = subprocess.Popen(["git", "fast-import", "--force", "--quiet"], cwd=ROOT, stdin=subprocess.PIPE)
    rw = Rewriter(name, cfg["prefix"], cfg.get("exclude", []))
    rewrite(export.stdout, imp.stdin, rw)
    imp.stdin.close()
    if export.wait() or imp.wait():
        raise SystemExit(f"{name}: fast-export/fast-import lỗi")
    print(f"   bỏ {rw.dropped} lần ghi file khớp exclude; tag: {len(tags)}")

    branch = f"import/{name}"
    head = subprocess.run(["git", "rev-parse", "--verify", "-q", "HEAD"], cwd=ROOT,
                          capture_output=True).returncode == 0
    if not head:
        raise SystemExit("repo gộp chưa có commit đầu tiên")
    already = subprocess.run(["git", "merge-base", "--is-ancestor", branch, "HEAD"],
                             cwd=ROOT).returncode == 0
    if already:
        print("   đã cập nhật, không có commit mới")
        return
    git("merge", "-q", "--no-stat", "--no-edit", "--allow-unrelated-histories", "-m",
        f"Nhập {name} ({src.name}@{ref}) vào {cfg['prefix']}/", branch)


def main(argv: list[str]) -> None:
    dry = "--dry-run" in argv
    names = [a for a in argv if not a.startswith("-")] or list(REPOS)
    dirty = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, capture_output=True,
                           text=True).stdout.strip()
    if dirty and not dry:
        raise SystemExit("repo gộp có thay đổi chưa commit; commit trước rồi chạy lại")
    for n in names:
        import_repo(n, REPOS[n], dry)


if __name__ == "__main__":
    main(sys.argv[1:])
