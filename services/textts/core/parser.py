"""Phân tích kịch bản hội thoại tiếng Nhật thành danh sách câu và khoảng lặng.

Cú pháp:
    # ghi chú
    [1] すみません、駅{えき}はどこですか。
    [2]{emotion=happy, speed=slow} あ、駅ですか。
        (dòng thụt đầu: nối vào câu trước)
    [pause=1500]

Đạo diễn (thuộc tính trong {...} của câu):
    emotion=happy|sad|angry|surprised, speed=slow|fast, pitch=-20..20
    fx=phone|whisper|far|radio|echo   hiệu ứng giọng (qua điện thoại, thì thầm, ở xa, loa thông báo, vang)
    vol=-6                            to/nhỏ hơn (dB)
    overlap=400                       nói chen: bắt đầu trước khi câu trước kết thúc 400 ms
    accent=2/0                        (AivisSpeech) vị trí accent từng cụm, 0 = bằng; số cụm phải khớp câu
    tempo=0.8..1.5                    (AivisSpeech) nhịp điệu của lời đọc, 1 = bình thường
    pre=300, post=500                 lặng trước/sau câu, ms (post cộng vào khoảng nghỉ trước câu sau)
Bản dịch: [1] こんにちは。 // Xin chào.
Cảnh & hiệu ứng:
    [sfx=chuong-cua]                  chèn hiệu ứng (chiếm thời gian)
    [sfx=chuong-cua, overlay, vol=-6] chồng lên câu kế tiếp
    [bgm=quan-ca-phe]                 đổi âm nền từ đây; nhiều lớp: [bgm=mua+duong-pho@-26]; tắt: [bgm=off]

Cũng nhận dạng dạng rút gọn không có ngoặc, khi số đứng ngay đầu dòng:
    1 すみません、駅はどこですか。
    2: はい、あちらです。
"""
from __future__ import annotations

import re

from core.readings import apply_readings

LINE_RE = re.compile(r"^\s*\[(\d+)\]\s*(?:\{([^}|]*=[^}]*)\})?\s*(.*)$")
# Dạng rút gọn: số vai ở đầu dòng (không thụt), sau đó là khoảng trắng hoặc dấu : ： . 、
BARE_LINE_RE = re.compile(r"^(\d+)[ \t:：.、]+(.+)$")
PAUSE_RE = re.compile(r"^\s*\[\s*pause\s*=\s*(\d+)\s*\]\s*$", re.I)
SFX_RE = re.compile(r"^\s*\[\s*sfx\s*=\s*(.+?)\s*\]\s*$", re.I)
BGM_RE = re.compile(r"^\s*\[\s*bgm\s*=\s*(.*?)\s*\]\s*$", re.I)
TRANSLATION_SEP = " // "
# {漢字|かな} (chuẩn QBank), 漢字{かな}, 漢字(かな) hoặc 漢字（かな）: giữ chữ Hán để hiển thị, gửi kana cho engine.
# Chỉ nhận khi trong ngoặc toàn là kana và ngay trước ngoặc (hoặc trước dấu |) là chữ Hán, để không nuốt ghi chú thường.
RUBY_RE = re.compile(
    r"\{([一-鿿々]+)\|([぀-ヿー]+)\}|([一-鿿々]+)(?:\{([぀-ヿー]+)\}|[(（]([぀-ヿー]+)[)）])"
)


def ruby_base(m: "re.Match[str]") -> str:
    """Phần chữ Hán của một chú âm khớp RUBY_RE."""
    return m[1] or m[3]


def ruby_reading(m: "re.Match[str]") -> str:
    """Phần kana của một chú âm khớp RUBY_RE (dù viết bằng {漢字|かな}, 漢字{かな} hay ngoặc tròn)."""
    return m[2] or m[4] or m[5]


# Số đứng ngay trước chú âm: "3問{さんもん}" ghi cả cách đọc của số, "1番{ばん}" chỉ ghi hậu tố.
_NUMBER_BEFORE = re.compile(r"(第?)([0-9０-９]+(?:[.,．，][0-9０-９]+)*)$")
_DIGIT_READINGS = {
    1: ("いち", "いっ", "ひと"),
    2: ("に", "ふた", "ふつ"),
    3: ("さん", "み", "みっ"),
    4: ("よん", "よ", "よっ", "し"),
    5: ("ご", "いつ"),
    6: ("ろく", "ろっ", "むっ", "むい"),
    7: ("なな", "しち", "なの"),
    8: ("はち", "はっ", "よう", "やっ"),
    9: ("きゅう", "く", "ここの"),
}
_TEN_READINGS = ("じゅう", "じゅっ", "じっ")
# Cách đọc của từng trợ số từ (theo chữ Hán đầu tiên). Chỉ bỏ số khi cách đọc là "số + trợ số từ",
# để "2人{にん}" hay "4試合{しあい}" không bị mất số.
_COUNTERS = {
    "問": ("もん",), "人": ("り", "にん"), "枚": ("まい",), "時": ("じ",), "課": ("か",), "番": ("ばん",),
    "日": ("か", "にち"), "文": ("ぶん",), "個": ("こ",), "分": ("ふん", "ぷん"), "年": ("ねん",),
    "月": ("がつ", "げつ"), "回": ("かい",), "本": ("ほん", "ぼん", "ぽん"), "歳": ("さい",), "才": ("さい",),
    "円": ("えん",), "冊": ("さつ",), "台": ("だい",), "杯": ("はい", "ばい", "ぱい"),
    "匹": ("ひき", "びき", "ぴき"), "階": ("かい", "がい"), "秒": ("びょう",), "週": ("しゅう",),
    "章": ("しょう",), "点": ("てん",), "名": ("めい",), "度": ("ど",), "件": ("けん",),
}
_WHOLE = {(1, "日"): "ついたち", (10, "日"): "とおか", (20, "日"): "はつか", (20, "歳"): "はたち", (20, "才"): "はたち"}


def _number_readings(n: int) -> tuple[str, ...]:
    """Các cách viết kana của số 1..99 (kể cả biến âm trước trợ số từ)."""
    tens, ones = divmod(n, 10)
    if tens == 0:
        return _DIGIT_READINGS.get(ones, ())
    if tens > 9:
        return ()
    heads = [""] if tens == 1 else [r for r in _DIGIT_READINGS[tens] if r in ("に", "さん", "よん", "ご", "ろく", "なな", "はち", "きゅう")]
    if ones == 0:
        return tuple(h + t for h in heads for t in _TEN_READINGS)
    return tuple(h + "じゅう" + o for h in heads for o in _DIGIT_READINGS[ones])


def _spoken_number(number: str, base: str, reading: str) -> bool:
    """Cách đọc đã bắt đầu bằng chính con số đó hay chưa."""
    if not number.isdecimal():
        return False
    n = int(number)
    if reading.startswith(_WHOLE.get((n, base[0]), "\0")):
        return True
    counters = _COUNTERS.get(base[0], ())
    return any(reading.startswith(num + c) for num in _number_readings(n) for c in counters)


# "第1{だいいち}会議室": chú âm gắn thẳng sau chữ số, không có chữ Hán làm gốc.
_NUMBER_RUBY = re.compile(r"(第?)([0-9０-９]+)\{([぀-ヿー]+)\}")

# Ô trống điền từ trong câu hỏi: (　) / ( ) / （）. AivisSpeech nuốt dấu ngoặc và
# chỉ để lại khoảng lặng ~0,1 s nên nghe như câu hoàn chỉnh; đổi thành "………"
# (đo thật: 0,42–0,70 s) để người học nghe ra chỗ trống cần điền.
BLANK_RE = re.compile(r"[（(][\s　]*[）)]")
BLANK_PAUSE = "………"


def _number_ruby(m: "re.Match[str]", keep: str) -> str:
    """`keep="reading"` cho chuỗi đọc, `"number"` cho chuỗi hiển thị; chú âm không khớp số thì để nguyên."""
    ordinal, number, reading = m[1], m[2], m[3]
    if not number.isdecimal():
        return m[0]
    spoken = _number_readings(int(number))
    if ordinal and reading.startswith("だい") and reading[2:] in spoken:
        return reading if keep == "reading" else ordinal + number
    if reading in spoken:
        return ordinal + reading if keep == "reading" else ordinal + number
    return m[0]


def ruby_to_kana(text: str) -> str:
    """Thay mỗi chú âm bằng kana; bỏ chữ số (và 第) mà phần kana đã đọc, để engine không đọc hai lần."""
    text = BLANK_RE.sub(BLANK_PAUSE, text)
    text = _NUMBER_RUBY.sub(lambda m: _number_ruby(m, "reading"), text)
    out: list[str] = []
    last = 0
    for m in RUBY_RE.finditer(text):
        before = text[last:m.start()]
        reading = ruby_reading(m)
        if num := _NUMBER_BEFORE.search(before):
            ordinal, number = num[1], num[2]
            if ordinal and reading.startswith("だい") and _spoken_number(number, ruby_base(m), reading[2:]):
                before = before[: num.start()]
            elif _spoken_number(number, ruby_base(m), reading):
                before = before[: num.start(2)]
        out.append(before)
        out.append(reading)
        last = m.end()
    out.append(text[last:])
    return "".join(out)


def normalize_ruby(text: str) -> str:
    """Quy đổi cú pháp {漢字|かな} (QBank) về chuẩn 漢字{かな} của textts."""
    return re.sub(r"\{([一-鿿々]+)\|([぀-ヿー]+)\}", r"\1{\2}", text)


def to_tts_text(display: str) -> str:
    """Chuỗi gửi engine: thay mỗi chú âm bằng phần kana."""
    return ruby_to_kana(display)


def to_plain(display: str) -> str:
    """Bản không furigana (cho phụ đề): bỏ phần chú âm, giữ chữ Hán."""
    return RUBY_RE.sub(ruby_base, _NUMBER_RUBY.sub(lambda m: _number_ruby(m, "number"), display))


class ScriptError(ValueError):
    """Lỗi cú pháp kịch bản, kèm số dòng để giáo viên sửa."""


def parse_attrs(raw: str | None) -> dict[str, str]:
    if not raw:
        return {}
    attrs: dict[str, str] = {}
    for part in raw.split(","):
        if "=" not in part:
            continue
        k, v = part.split("=", 1)
        attrs[k.strip()] = v.strip()
    return attrs


def _check_line_attrs(attrs: dict[str, str], line_no: int) -> None:
    """Kiểm tra sớm các thuộc tính đạo diễn có khoảng giá trị, để báo đúng dòng khi sai."""
    if "accent" in attrs and not re.match(r"^\d+(/\d+)*$", attrs["accent"]):
        raise ScriptError(f"Dòng {line_no}: accent phải dạng 2 hoặc 2/0, nhận được: {attrs['accent']}")
    if "tempo" in attrs:
        try:
            ok = 0.5 <= float(attrs["tempo"]) <= 2.0
        except ValueError:
            ok = False
        if not ok:
            raise ScriptError(f"Dòng {line_no}: tempo phải là số từ 0.5 đến 2.0, nhận được: {attrs['tempo']}")
    for key in ("pre", "post"):
        if key in attrs and not re.match(r"^\d+$", attrs[key]):
            raise ScriptError(f"Dòng {line_no}: {key} phải là số ms (không âm), nhận được: {attrs[key]}")


def parse_sfx(spec: str, line_no: int) -> dict:
    """"chuong-cua, overlay, vol=-6" -> {"path": "chuong-cua", "overlay": True, "volume_db": -6.0}."""
    parts = [p.strip() for p in spec.split(",")]
    out: dict = {"path": parts[0]}
    for p in parts[1:]:
        low = p.lower()
        if low in ("overlay", "chong", "chồng"):
            out["overlay"] = True
        elif low.startswith(("vol=", "volume=")):
            try:
                out["volume_db"] = float(low.split("=", 1)[1])
            except ValueError:
                raise ScriptError(f"Dòng {line_no}: âm lượng không hợp lệ: {p}") from None
        elif p:
            raise ScriptError(f"Dòng {line_no}: tùy chọn sfx không rõ: {p} (dùng overlay, vol=-6)")
    return out


def parse_script(text: str, readings: dict[str, str] | None = None) -> list[dict]:
    items: list[dict] = []
    cur: dict | None = None
    for line_no, raw in enumerate(text.splitlines(), 1):
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        if m := PAUSE_RE.match(raw):
            items.append({"type": "pause", "ms": int(m[1]), "src_line": line_no})
            cur = None
        elif m := SFX_RE.match(raw):
            items.append({"type": "sfx", "src_line": line_no, **parse_sfx(m[1], line_no)})
            cur = None
        elif m := BGM_RE.match(raw):
            spec = m[1].strip()
            layers = [] if spec.lower() in ("", "off", "none", "tat", "tắt") else [x.strip() for x in spec.split("+") if x.strip()]
            items.append({"type": "bgm", "layers": layers, "src_line": line_no})
            cur = None
        elif m := LINE_RE.match(raw):
            attrs = parse_attrs(m[2])
            _check_line_attrs(attrs, line_no)
            cur = {
                "type": "line",
                "role": m[1],
                "attrs": attrs,
                "text": m[3].strip(),
                "src_line": line_no,
            }
            items.append(cur)
        elif m := BARE_LINE_RE.match(raw):
            cur = {
                "type": "line",
                "role": m[1],
                "attrs": {},
                "text": m[2].strip(),
                "src_line": line_no,
            }
            items.append(cur)
        elif raw.lstrip().startswith("["):
            # Thẻ không hợp lệ (ví dụ [pause=abc]): báo lỗi, không nuốt vào lời thoại
            raise ScriptError(f"Dòng {line_no}: thẻ không hợp lệ: {raw.strip()}")
        elif cur is not None:  # dòng nối tiếp
            cur["text"] += raw.strip()
        else:
            raise ScriptError(f"Dòng {line_no}: thiếu thẻ vai [1]/[2]/[3]")

    lines_only = [it for it in items if it["type"] == "line"]
    if not lines_only:
        raise ScriptError("Kịch bản không có câu thoại nào")

    for i, it in enumerate(items):
        it["id"] = f"L{i + 1:03d}"
        if it["type"] == "line":
            text, sep, tr = it["text"].partition(TRANSLATION_SEP)
            if sep:
                it["text"] = text.strip()
                it["translation"] = tr.strip()
            it["display"] = apply_readings(normalize_ruby(it["text"]), readings or {})  # giữ furigana để hiển thị
            it["tts_text"] = to_tts_text(it["display"])  # gửi kana cho engine
            it["plain"] = to_plain(it["display"])        # bản không furigana cho phụ đề
    return items


def roles_used(items: list[dict]) -> set[str]:
    return {it["role"] for it in items if it["type"] == "line"}
