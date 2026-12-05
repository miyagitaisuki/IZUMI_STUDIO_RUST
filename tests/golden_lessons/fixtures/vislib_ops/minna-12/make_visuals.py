"""Visuals builder for Minna no Nihongo Lesson 12 (`minna-12`)."""
import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_travel", warn_script=True)

L.intro(
    title="第12課 きのう寒かった！",
    subtitle="N5 文法・会話",
    text="「きのう寒{さむ}いでした」。これ、どこが間違{まちが}いでしょうか？",
    translation="Nói 'hôm qua lạnh' là 'samui deshita', sai ở chỗ nào nhỉ?",
    sprite="thinking.png",
    video_bg="video/hooks/16x9/hook_tokyo_morning_commute.mp4",
    save=True,
)
L.outro(
    title="また次の授業で！",
    subtitle="復習しよう",
    text="今日{きょう}の表現{ひょうげん}、ぜひ声{こえ}に出{だ}して使{つか}ってみてくださいね！",
    translation="Hãy đọc to và dùng thử các mẫu câu hôm nay trong đời thật nhé!",
    sprite="happy.png",
    save=True,
)


def _rel_at(cue_idx: int, span_start: int, span_end: int) -> float:
    """Compute relative seconds of `cue_idx` inside `[span_start..span_end]` via AudioManifest."""
    anchor = L.audio.span(span_start, span_end)
    return L.audio.at(cue_idx).relative_to(anchor.start_s)


def _with_poses(scene: dict, poses: list[str]) -> dict:
    """Assign per-line Izumi poses (`izumi_travel`) while preserving Fumi/Hana cast sprites."""
    for line, pose in zip(scene.get("lines") or [], poses):
        if line.get("who") == WHO["1"]:
            line["sprite"] = resolve_sprite(L.outfit, pose)
    return scene


def _prep(scene_dict: dict, bg: str, pose: str) -> dict:
    """Attach consistent outfit sprite and background to a standalone template scene."""
    scene_dict["background"] = bg
    scene_dict["sprite"] = resolve_sprite(L.outfit, pose)
    return scene_dict


# 1. s01_title_hook (u00..u01)
s01 = title_card(
    "第{だい}12課{か} 寒{さむ}かった！",
    subtitle="❌「寒{さむ}いでした」→ ⭕ 寒{さむ}かったです",
    tone="pink",
)
s01["badge"] = "NG!"
s01 = L.conv(
    _prep(s01, BG.STATION_BG, "surprised.png"),
    0,
    1,
    overlay=OVERLAY.IMPACT_FLASH,
    accent=ACCENT.BADGE_SWEAT,
    accent_at=L.audio.at(0),
    accent_duration=2.2,
    sfx=[{"kind": "impact_flash_hit", "at_s": _rel_at(0, 0, 1)}],
)

# 2. s02_drama_open (u02..u07)
s02 = _with_poses(
    L.vn(
        2,
        7,
        BG.CAFE_BG,
        "smile.png",
        board=kaiwa(
            "きのうの感想{かんそう}",
            [
                ("はな", "第{だい}四課{よんか}で「でした」を習{なら}いましたよ。", "Mình học 'deshita' rồi mà.", 2),
                ("ふみ", "形容詞{けいようし}の「い」はルールが違{ちが}うんだ。", "Tính từ đuôi 'i' khác đấy.", 3),
                ("いずみ", "今日{きょう}は過去{かこ}の感想{かんそう}と比{くら}べ方{かた}を学{まな}びます。", "Hôm nay học quá khứ & so sánh.", 4),
                ("いずみ", "二{ふた}人{り}の理想{りそう}の会話{かいわ}を聞{き}いてみましょう。", "Nghe thử đoạn nói đúng nhé.", 5),
                ("ふみ", "はなさん、週末{しゅうまつ}の旅行{りょこう}はどうでしたか。", "Chuyến đi cuối tuần thế nào?", 6),
                ("はな", "とても楽{たの}しかった！町{まち}より静{しず}かでした。", "Vui lắm! Yên tĩnh hơn thành phố.", 7),
            ],
        ),
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(5),
        accent_duration=2.4,
        sfx=[{"kind": "camera_shutter", "at_s": _rel_at(2, 2, 7)}],
    ),
    ["thinking.png", "thinking.png", "smile.png", "pointing.png", "happy.png", "happy.png"],
)

# 3. s03_vn_why (u08..u11)
s03 = _with_poses(
    L.vn(
        8,
        11,
        BG.CLASS,
        "smile.png",
        bubbles={
            8: ("第{だい}4課{よんか}：行{い}きました", "Động từ quá khứ (đã học)"),
            10: ("「寒{さむ}いです」→ 2つのルール", "Hai nhóm biến đổi quá khứ"),
            11: ("今日{きょう}の言葉{ことば}", "Xem từ vựng ngay nào!"),
        },
        overlay=OVERLAY.WASHI_PAPER,
        accent=ACCENT.BADGE_QUESTION,
        accent_at=L.audio.at(8),
        accent_duration=2.4,
        sfx=[{"kind": "whoosh", "at_s": _rel_at(8, 8, 11)}],
    ),
    ["thinking.png", "smile.png", "pointing.png", "happy.png"],
)

# 4. s04_cards_weather (u12..u16)
s04 = _with_poses(
    L.vn(
        12,
        16,
        BG.RAINY,
        "pointing.png",
        board=cards(
            "季節{きせつ}と天気{てんき}",
            [
                ("季節{きせつ}", "Mùa", "🗓️", 12),
                ("春{はる}・夏{なつ}", "Xuân / Hạ", "🌸", 13),
                ("秋{あき}・冬{ふゆ}", "Thu / Đông", "🍁", 14),
                ("天気{てんき}", "Thời tiết", "🌤️", 15),
                ("雨{あめ}", "Mưa", "☔", 15),
                ("雪{ゆき}", "Tuyết", "❄️", 16),
            ],
        ),
        overlay={"kind": "progress_pill", "total": 6},
    ),
    ["pointing.png", "happy.png", "smile.png", "thinking.png", "happy.png"],
)

# 5. s05_vn_adj (u17..u22)
s05 = _with_poses(
    L.vn(
        17,
        22,
        BG.CAFE_BG,
        "pointing.png",
        bubbles={
            18: ("暖{あたた}かい ↔ 涼{すず}しい", "Ấm áp ↔ Mát mẻ"),
            19: ("甘{あま}い ↔ 辛{から}い？", "Ngọt ↔ ... đọc là gì nhỉ?"),
            20: ("辛{から}い ＝ からい", "Chú ý: つらい là vất vả!"),
            21: ("重{おも}い・軽{かる}い / 簡単{かんたん}な", "Nặng・Nhẹ / Đơn giản"),
            22: ("形容詞{けいようし} OK!", "Vào ngữ pháp nhé!"),
        },
        danmaku={
            18: [("暖{あたた}かい", "ấm áp"), ("涼{すず}しい", "mát mẻ")],
            19: ("甘{あま}い", "ngọt"),
            20: ("辛{から}い (からい)", "cay ≠ つらい (vất vả)"),
            21: [("重{おも}い・軽{かる}い", "nặng ・ nhẹ"), ("簡単{かんたん}な", "đơn giản, dễ")],
        },
        overlay=OVERLAY.WASHI_PAPER,
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(20),
        accent_duration=2.4,
        sfx=[
            {"kind": "pop", "at_s": _rel_at(18, 17, 22)},
            {"kind": "pop", "at_s": _rel_at(19, 17, 22)},
            {"kind": "pop", "at_s": _rel_at(20, 17, 22)},
            {"kind": "pop", "at_s": _rel_at(21, 17, 22)},
        ],
    ),
    ["pointing.png", "smile.png", "thinking.png", "surprised.png", "happy.png", "happy.png"],
)

# 6. s06_compare_na (u23..u27)
s06 = L.conv(
    _prep(
        compare(
            "名詞{めいし}・な形容詞{けいようし}",
            "現在{げんざい}（〜です）",
            [
                "N：雨{あめ}[[です]]",
                "なA：ひま[[です]]",
                "❌ [[じゃありません]]",
            ],
            "過去{かこ}（〜[[でした]]）",
            [
                "N：雨{あめ}[[でした]]",
                "なA：ひま[[でした]]",
                "❌ [[じゃありませんでした]]",
            ],
            left_tone="sky",
            right_tone="sun",
        ),
        BG.SEMINAR,
        "pointing.png",
    ),
    23,
    27,
    overlay=OVERLAY.GRID_NOTEBOOK,
    accent=ACCENT.SWAP_ARROWS,
    accent_at=L.audio.at(24),
    accent_duration=2.4,
)

# 7. s07a_chalk_iadj (u28..u32)
s07a = _with_poses(
    L.vn(
        28,
        32,
        BG.CLASS,
        "pointing.png",
        board=chalkboard(
            "い形容詞{けいようし}の過去{かこ}",
            "い → [[かった]]です\n否定{ひてい}：い → [[くなかった]]です",
            meaning="❌ 寒{さむ}いでした → ⭕ 寒{さむ}[[かった]]です",
            note="例外{れいがい}：いい → [[よかった]]です",
        ),
        overlay=OVERLAY.DUST_PARTICLES,
        accent=ACCENT.BADGE_SWEAT,
        accent_at=L.audio.at(31),
        accent_duration=2.4,
    ),
    ["pointing.png", "pointing.png", "thinking.png", "surprised.png", "happy.png"],
)

# 8. s07b_ink_iadj (u33..u36) — solo Izumi, no listenerSprite
s07b = _with_poses(
    L.vn(
        33,
        36,
        BG.CLASS,
        "pointing.png",
        ink=chalk(
            ("write", "1. 寒い ： 寒かった", _rel_at(33, 33, 36)),
            ("write", "2. いい ： よかった", _rel_at(34, 33, 36)),
        ),
        overlay=OVERLAY.DUST_PARTICLES,
    ),
    ["pointing.png", "pointing.png", "happy.png", "smile.png"],
)

# 9. s08_drills_past (u37..u46)
s08 = _with_poses(
    L.vn(
        37,
        46,
        BG.DESK,
        "pointing.png",
        board=drills(
            "過去{かこ}に変{か}えよう",
            [
                ("雨{あめ}", "→ きのう 雨{あめ}でした", 39),
                ("暇{ひま}", "→ 暇{ひま}じゃありませんでした", 41),
                ("楽{たの}しい", "→ とても 楽{たの}しかったです", 43),
                ("いい", "→ 天気{てんき}が よかったです", 45),
            ],
            mode="attach",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        accent=ACCENT.STAR,
        accent_at=L.audio.at(46),
        accent_duration=2.2,
    ),
    [
        "pointing.png", "listening.png", "happy.png", "listening.png",
        "happy.png", "listening.png", "happy.png", "listening.png",
        "happy.png", "smile.png",
    ],
)

# 10. s09_title_comp (u47..u48)
s09 = L.conv(
    _prep(
        title_card(
            "比{くら}べて選{えら}ぼう",
            subtitle="より・どちらが・いちばん",
            tone="sky",
        ),
        BG.STATION,
        "smile.png",
    ),
    47,
    48,
    overlay=OVERLAY.WHITE_FLASH,
)

# 11. s10_grammar_yori (u49..u52)
s10 = L.conv(
    _prep(
        grammar(
            "Aは Bより ～です",
            [
                ("A は", "Chủ đề", "pink"),
                ("B より", "Mốc so sánh", "sky"),
                ("〜です", "Tính chất", "mint"),
            ],
            join="+",
            result=("山{やま}は 町{まち}より 涼{すず}しいです", "Núi mát hơn thành phố"),
            note="新幹線{しんかんせん}は バスより 速{はや}いです",
            background=BG.STATION_BG,
        ),
        BG.STATION_BG,
        "pointing.png",
    ),
    49,
    52,
    overlay={"kind": "progress_pill", "total": 2},
    accent=ACCENT.BADGE_AHA,
    accent_at=L.audio.at(52),
    accent_duration=2.2,
)

# 12. s11_compare_choice (u53..u56)
s11 = L.conv(
    _prep(
        compare(
            "どちらが・いちばん",
            "2つ：[[どちら]]が",
            [
                "N1 と N2 と [[どちら]]",
                "N1 のほうが ～",
                "[[どちらも]] ～",
            ],
            "3つ以上{いじょう}：[[一番{いちばん}]]",
            [
                "N で 何{なに}・いつ が",
                "N が [[いちばん]] です",
            ],
            left_tone="sky",
            right_tone="sun",
        ),
        BG.LOUNGE,
        "pointing.png",
    ),
    53,
    56,
    overlay=OVERLAY.GRID_NOTEBOOK,
    accent=ACCENT.BADGE_QUESTION,
    accent_at=L.audio.at(55),
    accent_duration=2.4,
)

# 13. s12_chart_seasons (u57..u60)
s12 = L.conv(
    _prep(
        chart(
            "好{す}きな季節{きせつ}",
            [
                ("春{はる}", 30, "pink"),
                ("夏{なつ}", 15, "sky"),
                ("秋{あき}", 40, "sun"),
                ("冬{ふゆ}", 15, "mint"),
            ],
            kind="bar",
            highlight=2,
            unit="%",
        ),
        BG.SHRINE,
        "happy.png",
    ),
    57,
    60,
    overlay=OVERLAY.WASHI_PAPER,
    accent=ACCENT.STAR,
    accent_at=L.audio.at(59),
    accent_duration=2.2,
)

# 14. s13_drills_quiz (u61..u70)
s13 = _with_poses(
    L.vn(
        61,
        70,
        BG.DESK2,
        "pointing.png",
        board=drills(
            "5秒{ごびょう}で文{ぶん}を作{つく}ろう",
            [
                ("きのう・暑{あつ}い", "きのうは 暑{あつ}かったです", 62, 63),
                ("テスト・簡単{かんたん}", "テストは 簡単{かんたん}でした", 64, 65),
                ("電車{でんしゃ}・バス・速{はや}い", "電車{でんしゃ}は バスより 速{はや}いです", 66, 67),
                ("日本料理{にほんりょうり}・すし", "日本料理{にほんりょうり}で すしが 一番{いちばん} 好{す}きです", 68, 69),
            ],
            mode="quiz",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        accent=ACCENT.TIMER_RING,
        accent_at=L.audio.at(62),
        accent_duration=5.0,
    ),
    [
        "pointing.png", "listening.png", "happy.png", "listening.png",
        "happy.png", "listening.png", "happy.png", "listening.png",
        "happy.png", "happy.png",
    ],
)

# 15. s14_vn_lead_step1 (u71..u71) — solo Izumi, no listenerSprite
s14 = _with_poses(
    L.vn(
        71,
        71,
        BG.CAFE,
        "smile.png",
        bubbles={
            71: ("会話{かいわ}ステップ1：聞{き}こう", "Nghe trọn vẹn hội thoại mẫu"),
        },
        overlay=OVERLAY.LINE_BADGE,
    ),
    ["smile.png"],
)

# 16. s15_dialogue_step1 (u72..u79) — pure 2-speaker dialogue, no Izumi sprite & no listenerSprite
s15 = L.conv(
    L.dialogue(
        72,
        79,
        background=BG.CAFE_BG,
        title="ステップ1：お昼{ひる}の会話{かいわ}",
        layout="bubbles",
    ),
    72,
    79,
    sfx=[{"kind": "pop", "at_s": _rel_at(72, 72, 79)}],
)

# 17. s16_drills_step2_shadow (u80..u84)
s16 = _with_poses(
    L.vn(
        80,
        84,
        BG.CLASS,
        "pointing.png",
        board=drills(
            "ステップ2：まねして言{い}おう",
            [
                ("きのうの ラーメン屋{や}", "はどうでしたか。", 81),
                ("スープは 少{すこ}し", "辛{から}かったです。", 82),
                ("うどんのほうが", "軽{かる}くて いいですね。", 83),
                ("てんぷらが", "いちばん 好{す}きです。", 84),
            ],
            mode="attach",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        accent=ACCENT.MIC_SPEAK,
        accent_at=L.audio.at(81),
        accent_duration=3.2,
    ),
    ["pointing.png", "listening.png", "happy.png", "happy.png", "happy.png"],
)

# 18. s16b_vn_lead_step3 (u85..u86) — solo Izumi, no listenerSprite
s16b = _with_poses(
    L.vn(
        85,
        86,
        BG.LOUNGE,
        "happy.png",
        bubbles={
            85: ("ステップ3：なりきり会話{かいわ}", "Bước 3: Đóng vai thực chiến!"),
            86: ("あなたは「はなさん」役{やく}", "Trả lời anh Fumi trong 5 giây!"),
        },
        overlay=OVERLAY.LINE_BADGE,
    ),
    ["happy.png", "pointing.png"],
)

# 19. s17_drills_step3_roleplay (u87..u93)
s17 = _with_poses(
    L.vn(
        87,
        93,
        BG.CAFE_BG,
        "listening.png",
        board=drills(
            "ステップ3：なりきり会話{かいわ}",
            [
                ("きのう・寒{さむ}い", "寒{さむ}かったです", 87, 88),
                ("お茶{ちゃ}とコーヒー・お茶{ちゃ}", "お茶{ちゃ}のほうが いいです", 89, 90),
                ("季節{きせつ}・秋{あき}", "秋{あき}が いちばん 好{す}きです", 91, 92),
            ],
            mode="quiz",
        ),
        overlay={"kind": "progress_pill", "total": 3},
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(92),
        accent_duration=2.4,
    ),
    [
        "listening.png", "happy.png", "listening.png", "happy.png",
        "listening.png", "happy.png", "happy.png",
    ],
)

# 20. s18_vn_lead_practice (u94..u95)
s18 = _with_poses(
    L.vn(
        94,
        95,
        BG.SEMINAR,
        "smile.png",
        bubbles={
            94: ("クイズに挑戦{ちょうせん}！", "Thử thách 3 câu trắc nghiệm"),
            95: ("全問{ぜんもん}正解{せいかい}をめざそう！", "Cẩn thận các bẫy nhé!"),
        },
        sfx=[{"kind": "whoosh", "at_s": _rel_at(94, 94, 95)}],
    ),
    ["smile.png", "happy.png"],
)

# 21. s19_practice_quiz (u96..u101 -> 3 questions)
s19_1 = _prep(
    L.practice(
        96,
        97,
        question="きのうの コンサートは（　）。",
        options=["たのしいでした", "たのしかったです", "たのしくでした"],
        answer=1,
        explain="い形容詞{けいようし}は「い」を取{と}って「かった」",
        delay=round(L.audio.utterance(96).duration_s, 1),
        title="クイズ 1/3",
        think=5,
    ),
    BG.CLASS,
    "pointing.png",
)
s19_2 = _prep(
    L.practice(
        98,
        99,
        question="先週{せんしゅう}の 天気{てんき}は とても（　）。",
        options=["いかったです", "いいでした", "よかったです"],
        answer=2,
        explain="「いい」の過去{かこ}は「よかった」",
        delay=round(L.audio.utterance(98).duration_s, 1),
        title="クイズ 2/3",
        think=5,
    ),
    BG.CLASS,
    "thinking.png",
)
s19_3 = _prep(
    L.practice(
        100,
        101,
        question="スポーツで（　）がいちばん おもしろいですか。",
        options=["どちら", "どれ", "なに"],
        answer=2,
        explain="3つ以上{いじょう}のグループは「なに」",
        delay=round(L.audio.utterance(100).duration_s, 1),
        title="クイズ 3/3",
        think=5,
    ),
    BG.CLASS,
    "happy.png",
)

# 22. s20_cards_culture (u102..u105)
s20 = _with_poses(
    L.vn(
        102,
        105,
        BG.SHRINE,
        "smile.png",
        board=cards(
            "日本{にほん}の会話{かいわ}マナー",
            [
                ("天気{てんき}のあいさつ", "Mở chuyện bằng thời tiết", "🌤️", 103),
                ("どちらも いいですね", "Khen cả hai giữ hòa khí", "🤝", 104),
            ],
        ),
        overlay=OVERLAY.LUMINOUS_RIBBON,
        accent=ACCENT.BADGE_HEART,
        accent_at=L.audio.at(104),
        accent_duration=2.4,
        sfx=[{"kind": "ethereal_swell", "at_s": _rel_at(102, 102, 105)}],
    ),
    ["smile.png", "pointing.png", "happy.png", "smile.png"],
)

# 23. s21_vn_challenge (u106..u113)
s21 = _with_poses(
    L.vn(
        106,
        113,
        BG.LOUNGE,
        "happy.png",
        bubbles={
            107: ("きのうの天気{てんき}はどうでしたか", "Hãy nói to trong 6 giây nhé!"),
            109: ("季節{きせつ}でいつがいちばん好{す}き？", "Hãy nói to trong 6 giây nhé!"),
            111: ("過去{かこ}の感想{かんそう}・比{くら}べ方{かた}", "Làm chủ Bài 12 rồi!"),
            112: ("寒{さむ}かった ⭕", "Không nhầm 'samui deshita' nữa!"),
            113: ("第{だい}12課{か} クリア！", "Hẹn gặp lại ở bài tiếp theo!"),
        },
        overlay=OVERLAY.BOKEH_WARM,
        accent=ACCENT.CONFETTI_BURST,
        accent_at=L.audio.at(112),
        accent_duration=2.6,
        sfx=[
            {"kind": "pop", "at_s": _rel_at(106, 106, 113)},
            {"kind": "pop", "at_s": _rel_at(107, 106, 113)},
            {"kind": "pop", "at_s": _rel_at(109, 106, 113)},
            {"kind": "pop", "at_s": _rel_at(111, 106, 113)},
        ],
    ),
    [
        "happy.png", "pointing.png", "happy.png", "pointing.png",
        "smile.png", "happy.png", "happy.png", "happy.png",
    ],
)

scenes = [
    s01, s02, s03, s04, s05, s06, s07a, s07b, s08, s09,
    s10, s11, s12, s13, s14, s15, s16, s16b, s17, s18,
    s19_1, s19_2, s19_3, s20, s21,
]

L.save(scenes, check=True, strict=True)

# Vertical Short around s07a_chalk_iadj / s07b_ink_iadj (trap + exception + 2 examples)
short(
    L,
    start=(28, 31),
    grammar={
        "cue": 32,
        "title": "い形容詞{けいようし}の過去{かこ}",
        "parts": [
            ("い-Adj", "Bỏ い", "pink"),
            ("かった", "Quá khứ", "sky"),
            ("です", "Lịch sự", "mint"),
        ],
        "join": "+",
        "result": ("寒{さむ}かったです", "Đã lạnh (❌ 寒いでした)"),
        "note": "❌ 寒{さむ}いでした → ⭕ 寒{さむ}かった / 例外{れいがい}：いい → よかった",
    },
    examples=[
        ("寒{さむ}い → 寒{さむ}かったです", "Đã lạnh (❌ 寒いでした)", 33),
        ("いい → よかったです", "Ngoại lệ của いい (tốt/đẹp)", 34),
    ],
    bg=BG.CLASS,
    sprite="pointing.png",
    examples_title="例文{れいぶん}",
)
