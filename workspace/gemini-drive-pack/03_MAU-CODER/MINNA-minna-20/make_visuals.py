import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

# Thống nhất trang phục: cô Izumi dùng izumi_school, Fumi & Hana dùng casual.
CAST["ふみ"] = "cast/fumi/fumi_casual/O01_"
CAST["はな"] = "cast/hana/hana_casual/O01_"

L = Lesson(__file__, outfit="izumi_school", warn_script=True)

L.intro(
    title="Bài 20: Thể thường 「普通形{ふつうけい}」",
    subtitle="Ngữ pháp & Hội thoại N5",
    text="「先生{せんせい}、あした暇{ひま}？」。この一言{ひとこと}、どこが危{あぶ}ないでしょうか？",
    translation="'Cô ơi, mai rảnh không?' — Một câu hỏi ngắn thế này, sai ở chỗ nào nhỉ?",
    sprite="surprised.png",
    video_bg="video/hooks/16x9/hook_classroom_desk.mp4",
    save=True,
)
L.outro(
    title="Hẹn gặp lại ở bài sau!",
    subtitle="Cùng ôn lại nhé",
    text="今日{きょう}の普通形{ふつうけい}と親{した}しい会話{かいわ}、ぜひ友達{ともだち}と使{つか}ってみてくださいね！",
    translation="Hãy thử áp dụng thể thường và cách nói thân mật hôm nay với bạn bè nhé!",
    sprite="cheer.png",
    save=True,
)


def _scene(spec, bg, *, sprite=None, badge=None):
    spec["background"] = bg
    if sprite is not None:
        spec["sprite"] = resolve_sprite(L.outfit, sprite)
    if badge is not None:
        spec["badge"] = badge
    return spec


scenes = [
    # s01_title_hook (cue 0..1)
    L.conv(
        _scene(
            title_card(
                "Bài 20: 「暇{ひま}？」",
                subtitle="Đúng ngữ pháp nhưng sai người nghe!",
            ),
            BG.CLASS,
            sprite="surprised.png",
            badge="NG!",
        ),
        0, 1,
        overlay=OVERLAY.IMPACT_FLASH,
        sfx=[{"kind": "impact_flash_hit"}],
        accent=ACCENT.BADGE_SWEAT,
        accent_at=L.audio.at(0),
        accent_duration=2.2,
    ),

    # s02_kaiwa_drama (cue 2..7)
    L.vn(
        2, 7,
        bg="scenes/background/bg_school_hallway.webp",
        sprite="pointing.png",
        board=kaiwa(
            "Tình huống: Nhầm người nghe",
            [
                (WHO["3"], "さっき先輩{せんぱい}も友達{ともだち}に「あした暇{ひま}？」って言{い}ったのに！", "Ban nãy anh Fumi cũng hỏi bạn thế mà!", 2),
                (WHO["2"], "あれは同{おな}じ年{とし}の友達{ともだち}だよ。先生{せんせい}にはだめなんだ。", "Đó là bạn cùng tuổi, nói với cô không được đâu.", 3),
                (WHO["1"], "大丈夫{だいじょうぶ}ですよ。文法{ぶんぽう}は正{ただ}しいですが、相手{あいて}が違{ちが}うんです。", "Không sao, ngữ pháp đúng nhưng nhầm người nghe.", 4),
                (WHO["1"], "今日{きょう}は親{した}しい会話{かいわ}の「普通形{ふつうけい}」、第{だい}20課{か}です！", "Hôm nay mình học thể thường Bài 20 nhé!", 5),
                (WHO["2"], "冬休{ふゆやす}み、どうするの？", "Nghỉ đông cậu định làm gì thế?", 6),
                (WHO["3"], "北海道{ほっかいどう}へ行{い}きたいけど、チケットが高{たか}いよ。", "Tớ muốn đi Hokkaido nhưng vé đắt lắm.", 7),
            ],
            reveal=True,
        ),
        overlay=OVERLAY.SPEEDLINES,
        sfx=[{"kind": "anime_speed_whoosh"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(4),
        accent_duration=2.4,
    ),

    # s03_vn_why (cue 8..11) — cô Izumi và Hana đối thoại
    L.vn(
        8, 11,
        bg=BG.CLASS,
        sprite="pointing.png",
        bubbles={
            9: ("アニメ・映画{えいが}・友達{ともだち}", "Đời thực đều dùng 「普通形」"),
            10: ("聞{き}き取{と}り・距離感{きょりかん}", "Không biết sẽ khó nghe & xa cách"),
            11: ("第{だい}20課{か}の言葉{ことば}", "Xem 12 từ vựng cốt lõi nhé!"),
        },
        overlay=OVERLAY.SUNBEAM_DIAGONAL,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_QUESTION,
        accent_at=L.audio.at(8),
        accent_duration=2.4,
    ),

    # s04_cards_vocab1 (cue 12..16)
    L.vn(
        12, 16,
        bg=BG.LIBRARY,
        sprite="smile.png",
        board=cards(
            "Từ vựng 1: Động từ & Xưng hô",
            [
                ("要{い}ります", "Cần (ví dụ: ビザが要る)", "📌", 13),
                ("調{しら}べます", "Tra cứu, tìm hiểu", "🔍", 13),
                ("修理{しゅうり}します", "Sửa chữa", "🔧", 13),
                ("僕{ぼく}", "Tớ, mình (nam dùng)", "🙋", 14),
                ("君{きみ}", "Cậu (thân mật, người dưới)", "👉", 14),
                ("言葉{ことば}", "Từ ngữ, ngôn ngữ", "💬", 14),
            ],
        ),
        overlay={"kind": "progress_pill", "total": 6},
        sfx=[{"kind": "pop"}],
    ),

    # s05_vn_vocab2 (cue 17..21)
    L.vn(
        17, 21,
        bg=BG.CAFE_BG,
        sprite="pointing.png",
        danmaku={
            17: [
                ("物価{ぶっか}", "Vật giá"),
                ("着物{きもの}", "Áo Kimono"),
                ("どっち", "Cái nào"),
                ("みんなで", "Mọi người cùng nhau"),
            ],
            18: [
                ("〜けど", "Nhưng (thân mật)"),
                ("うん／ううん", "Ừ / Không"),
            ],
        },
        bubbles={
            17: ("会話{かいわ}の言葉{ことば}", "Từ vựng hay gặp trong văn nói"),
            18: ("「〜けど」・うん／ううん", "Nối câu & cách trả lời thân mật"),
            21: ("言葉{ことば} OK!", "Vào ngữ pháp Bài 20 nhé!"),
        },
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(20),
        accent_duration=2.4,
    ),

    # s06_grammar_verb_plain (cue 22..25)
    L.conv(
        _scene(
            grammar(
                "Thể thường động từ: Ghép 4 ô",
                parts=[
                    ("辞書形{じしょけい}", "Bài 18", "pink"),
                    ("ない形{けい}", "Bài 17", "sky"),
                    ("た形{けい}", "Bài 19", "mint"),
                    ("なかった", "Ô mới duy nhất", "sun"),
                ],
                join="+",
                result=("行{い}かなかった", "Đã không đi"),
                note="Đổi 「ない」 thành 「なかった」 (như tính từ 「い」).",
                background=BG.SEMINAR,
            ),
            BG.SEMINAR,
            sprite="happy.png",
        ),
        22, 25,
        overlay=OVERLAY.GOD_RAY,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(25),
        accent_duration=2.4,
    ),

    # s07_compare_verb_polite_plain (cue 26..28)
    L.conv(
        _scene(
            compare(
                "Đổi 「ます形{けい}」 sang 「普通形{ふつうけい}」",
                "Thể lịch sự 「ます形{けい}」",
                [
                    "行{い}きます ／ 行{い}きません",
                    "行{い}きました",
                    "行{い}きませんでした",
                ],
                "Thể thường 「普通形{ふつうけい}」",
                [
                    "行{い}く ／ 行{い}かない",
                    "行{い}った",
                    "行{い}か[[なかった]]",
                ],
                left_tone="sky",
                right_tone="pink",
            ),
            BG.DESK,
            sprite="pointing.png",
        ),
        26, 28,
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.SWAP_ARROWS,
        accent_at=L.audio.at(26),
        accent_duration=2.4,
    ),

    # s08_vn_ink_verb (cue 29..32) — chỉ cô Izumi giảng trên bảng đen
    L.vn(
        29, 32,
        bg=BG.CLASS,
        sprite="pointing.png",
        ink=chalk(
            ("write", "1. 飲む ： 飲まない", L.audio.at(29)),
            ("write", "2. 飲んだ ： 飲まなかった", L.audio.at(30)),
            ("write", "3. ある ： ない・なかった", L.audio.at(31)),
        ),
        bubbles={
            32: ("動詞{どうし} OK!", "Đổi nhanh 4 động từ trong 3s!"),
        },
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "chalk"}],
    ),

    # s09_drills_verb_attach (cue 33..41)
    L.vn(
        33, 41,
        bg=BG.DESK2,
        sprite="happy.png",
        board=drills(
            "Luyện nhanh 3s: Động từ",
            [
                ("食{た}べます", "→ 食{た}べる", 34),
                ("飲{の}みません", "→ 飲{の}まない", 36),
                ("調{しら}べました", "→ 調{しら}べた", 38),
                ("行{い}きませんでした", "→ 行{い}かなかった", 40),
            ],
            mode="attach",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAR,
        accent_at=L.audio.at(40),
        accent_duration=2.2,
    ),

    # s10_chalk_adj_noun (cue 42..46) — chỉ cô Izumi đứng lớp
    L.vn(
        42, 46,
        bg=BG.CLASS,
        sprite="pointing.png",
        board=chalkboard(
            "Thể thường: Tính từ & Danh từ",
            "いA：高{たか}い ／ 高{たか}くない ／ 高{たか}かった ／ 高{たか}くなかった\nなA・N：暇{ひま}[[だ]] ／ じゃない ／ だった ／ じゃなかった",
            meaning="Cởi áo lịch sự 「です」: tính từ 「い」 giữ nguyên, 「な・N」 gắn 「だ」.",
            note="Quá khứ chỉ cần bỏ 「です」 từ Bài 12!",
        ),
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "chalk"}],
    ),

    # s11_compare_adj_trap (cue 47..49)
    L.conv(
        _scene(
            compare(
                "Tránh bẫy 「い」 + 「だ」",
                "Cách nói sai ❌",
                [
                    "高{たか}い[[だ]] ❌",
                    "暑{あつ}い[[だ]] ❌",
                    "いいかった ❌",
                ],
                "Cách nói đúng ⭕",
                [
                    "高{たか}い ⭕",
                    "暑{あつ}い ⭕",
                    "よかった・よくない ⭕",
                ],
                left_tone="pink",
                right_tone="mint",
            ),
            BG.SEMINAR,
            sprite="surprised.png",
        ),
        47, 49,
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAMP_NG,
        accent_at=L.audio.at(48),
        accent_duration=2.4,
    ),

    # s12_drills_adj_attach (cue 50..58)
    L.vn(
        50, 58,
        bg=BG.DESK,
        sprite="cheer.png",
        board=drills(
            "Luyện nhanh 3s: Tính từ & Danh từ",
            [
                ("おいしいです", "→ おいしい", 51),
                ("暇{ひま}じゃありません", "→ 暇{ひま}じゃない", 53),
                ("雨{あめ}でした", "→ 雨{あめ}だった", 55),
                ("よくありませんでした", "→ よくなかった", 57),
            ],
            mode="attach",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        sfx=[{"kind": "pop"}],
        accent=ACCENT.SWAP_ARROWS,
        accent_at=L.audio.at(51),
        accent_duration=2.4,
    ),

    # s13_image_casual_context (cue 59..62)
    L.conv(
        _scene(
            image_scene(
                "Văn nói thân mật ngoài đời",
                [
                    ("illustrations/mockups/mockup_smartphone_desk.png", "Tin nhắn cùng bạn bè"),
                    ("illustrations/character_art/trio_library.png", "Trò chuyện thân mật"),
                ],
            ),
            BG.LOUNGE,
            sprite="thinking.png",
        ),
        59, 62,
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        sfx=[{"kind": "camera_shutter"}],
        accent=ACCENT.BADGE_THINKING,
        accent_at=L.audio.at(60),
        accent_duration=2.4,
    ),

    # s14_grammar_casual_q (cue 63..67) — chỉ cô Izumi giảng 1 mình (cũng dùng cắt Short)
    L.conv(
        _scene(
            grammar(
                "Câu hỏi thân mật: Bỏ 「か」 và 「だ」",
                parts=[
                    ("暇{ひま}ですか", "Lịch sự", "pink"),
                    ("「か・だ」なし", "Bỏ ka và da", "sky"),
                    ("暇{ひま}？↗", "Lên giọng", "mint"),
                ],
                join="→",
                result=("あした暇{ひま}？", "Mai rảnh chứ?"),
                note="Trả lời: 「うん」(Ừ) / 「ううん」(Không).",
                background=BG.CAFE_BG,
            ),
            BG.CAFE_BG,
            sprite="pointing.png",
        ),
        63, 67,
        overlay=OVERLAY.GOD_RAY,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.AUDIO_WAVE,
        accent_at=L.audio.at(65),
        accent_duration=2.6,
    ),

    # s15_vn_ink_tips (cue 68..71) — chỉ cô Izumi giảng trên bảng đen
    L.vn(
        68, 71,
        bg=BG.CLASS,
        sprite="pointing.png",
        ink=chalk(
            ("write", "1. 助詞なし ： コーヒー飲む？", L.audio.at(68)),
            ("write", "2. 「が」を「けど」 ： 高いけど", L.audio.at(69)),
            ("write", "3. 「〜の？」 ： どうするの？", L.audio.at(70)),
        ),
        bubbles={
            71: ("コツ OK!", "Giờ xem dùng với ai nhé!"),
        },
        overlay=OVERLAY.BOKEH_COOL,
        sfx=[{"kind": "chalk"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(69),
        accent_duration=2.4,
    ),

    # s16_compare_who_to_use (cue 72..75)
    L.conv(
        _scene(
            compare(
                "Dùng thể thường với ai?",
                "Thể thường 「普通形{ふつうけい}」",
                [
                    "Bạn bè, người cùng tuổi",
                    "Gia đình, người nhỏ tuổi hơn",
                    "はな、あした暇{ひま}？ ⭕",
                ],
                "Thể lịch sự 「です・ます」",
                [
                    "Thầy cô, tiền bối, cấp trên",
                    "Người mới gặp lần đầu",
                    "先生{せんせい}、あした暇{ひま}ですか。 ⭕",
                ],
                left_tone="mint",
                right_tone="sky",
            ),
            "scenes/background/bg_school_gate_morning.webp",
            sprite="pointing.png",
        ),
        72, 75,
        overlay=OVERLAY.MAGICAL_TRANSITION,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.STAMP_OK,
        accent_at=L.audio.at(74),
        accent_duration=2.4,
    ),

    # s17_chart_politeness (cue 76..78)
    L.conv(
        _scene(
            chart(
                "Mức độ dùng 「普通形{ふつうけい}」",
                [
                    ("家族{かぞく}・親友{しんゆう}", 95, "mint"),
                    ("同級生{どうきゅうせい}", 85, "sky"),
                    ("先輩{せんぱい}（許可{きょか}後{ご}）", 45, "sun"),
                    ("先生{せんせい}・お客様{きゃくさま}", 0, "pink"),
                ],
                kind="bar",
                highlight=3,
                unit="%",
            ),
            BG.LOUNGE,
            sprite="smile.png",
        ),
        76, 78,
        overlay=OVERLAY.WASHI_PAPER,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAR,
        accent_at=L.audio.at(78),
        accent_duration=2.2,
    ),

    # s18_drills_quick_quiz (cue 79..88)
    L.vn(
        79, 88,
        bg=BG.DESK2,
        sprite="cheer.png",
        board=drills(
            "Đổi sang văn nói trong 5 giây",
            [
                ("日本{にほん}へ行{い}きますか。", "→ 日本{にほん}、行{い}く？", 80, 81),
                ("きのう、忙{いそが}しくありませんでした。", "→ きのう、忙{いそが}しくなかった。", 82, 83),
                ("このパソコン、要{い}りますか。", "→ このパソコン、要{い}る？", 84, 85),
                ("冬休{ふゆやす}みはどうしますか。", "→ 冬休{ふゆやす}み、どうするの？", 86, 87),
            ],
            mode="quiz",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        sfx=[{"kind": "ting"}],
        accent=ACCENT.TIMER_RING,
        accent_at=L.audio.at(80),
        accent_duration=5.0,
    ),

    # s19_vn_lead_step1 (cue 89) — chỉ cô Izumi
    L.vn(
        89, 89,
        bg=BG.CAFE,
        sprite="smile.png",
        bubbles={
            89: ("ステップ1：聞{き}こう", "Nghe trọn vẹn hội thoại"),
        },
        overlay={**OVERLAY.LINE_BADGE, "label": "会話"},
        sfx=[{"kind": "whoosh"}],
    ),

    # s20_dialogue_step1 (cue 90..97) — Fumi & Hana, KHÔNG đặt sprite cô Izumi
    L.conv(
        L.dialogue(
            90, 97,
            background=BG.SNOWY,
            title="Hội thoại: Kế hoạch nghỉ đông",
        ),
        90, 97,
        overlay=OVERLAY.BOKEH_WARM,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.AUDIO_WAVE,
        accent_at=L.audio.at(90),
        accent_duration=2.6,
    ),

    # s21_drills_step2_shadow (cue 98..102)
    L.vn(
        98, 102,
        bg=BG.CLASS,
        sprite="listening.png",
        board=drills(
            "Bước 2: Nghe và nhắc lại",
            [
                ("冬休{ふゆやす}み、", "どうするの？", 99),
                ("北海道{ほっかいどう}へ行{い}きたいけど、", "チケットが高{たか}いよ。", 100),
                ("ううん、", "きのうは調{しら}べなかった。", 101),
                ("うん、いいね！", "あしたカフェへ行{い}く？", 102),
            ],
            mode="attach",
        ),
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.MIC_SPEAK,
        accent_at=L.audio.at(99),
        accent_duration=3.2,
    ),

    # s22_vn_lead_step3 (cue 103..104) — chỉ cô Izumi
    L.vn(
        103, 104,
        bg=BG.LOUNGE,
        sprite="happy.png",
        bubbles={
            103: ("ステップ3：なりきり会話{かいわ}", "Bước 3: Đóng vai tương tác!"),
            104: ("あなたは友達{ともだち}役{やく}", "Đóng vai bạn thân trả lời trong 5s!"),
        },
        overlay={**OVERLAY.NEXT_STOP_HUD, "label": "Step 3: Roleplay"},
        sfx=[{"kind": "whoosh"}],
    ),

    # s23_drills_step3_roleplay (cue 105..111)
    L.vn(
        105, 111,
        bg=BG.PARK,
        sprite="cheer.png",
        board=drills(
            "Đóng vai: Trả lời Fumi trong 5s",
            [
                ("あした、暇{ひま}？（Có）", "→ うん、暇{ひま}だよ！", 105, 106),
                ("コーヒー飲{の}む？（Không）", "→ ううん、今{いま}は飲{の}まない。", 107, 108),
                ("きのうのテスト、難{むずか}しかった？（Không khó lắm）", "→ ううん、あまり難{むずか}しくなかったよ。", 109, 110),
            ],
            mode="quiz",
        ),
        overlay={"kind": "progress_pill", "total": 3},
        sfx=[{"kind": "ting"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(110),
        accent_duration=2.4,
    ),

    # s24_vn_lead_practice (cue 112..113)
    L.vn(
        112, 113,
        bg=BG.SEMINAR,
        sprite="pointing.png",
        bubbles={
            112: ("クイズに挑戦{ちょうせん}！", "Thử thách 3 câu trắc nghiệm"),
            113: ("ひっかけ注意{ちゅうい}！", "Kiểm tra 3 câu bẫy Bài 20 nhé!"),
        },
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "whoosh"}],
    ),

    # s25_practice_quiz (cue 114..119) — 3 câu trắc nghiệm JLPT N5, chỉ cô Izumi
    L.conv(
        _scene(
            L.practice(
                114, 115,
                question="Ａ：「あした、（　）？」　Ｂ：「うん、暇{ひま}だよ。」",
                options=["暇{ひま}だ", "暇{ひま}", "暇{ひま}な", "暇{ひま}のか"],
                answer=1,
                explain="Câu hỏi thân mật của tính từ 「な」 bỏ cả 「だ」 lẫn 「か」.",
                delay=round(L.audio.utterance(114).duration_s, 1),
                title="Trắc nghiệm 1/3: Bài 20",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        114, 115,
        sfx=[{"kind": "ting"}],
    ),
    L.conv(
        _scene(
            L.practice(
                116, 117,
                question="きのう、雨{あめ}だったから、どこへも（　）。",
                options=["行{い}きなかった", "行{い}かないかった", "行{い}くなかった", "行{い}かなかった"],
                answer=3,
                explain="Quá khứ phủ định thể thường: đổi 「行{い}かない」 thành 「行{い}かなかった」.",
                delay=round(L.audio.utterance(116).duration_s, 1),
                title="Trắc nghiệm 2/3: Bài 20",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        116, 117,
        sfx=[{"kind": "ting"}],
    ),
    L.conv(
        _scene(
            L.practice(
                118, 119,
                question="Ａ：「そのパソコン、高{たか}かった？」　Ｂ：「ううん、（　）。」",
                options=["高{たか}かったよ", "高{たか}くないよ", "高{たか}くなかったよ", "高{たか}いじゃなかったよ"],
                answer=2,
                explain="「ううん」 là phủ định quá khứ tính từ 「い」: 「高{たか}くなかったよ」.",
                delay=round(L.audio.utterance(118).duration_s, 1),
                title="Trắc nghiệm 3/3: Bài 20",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        118, 119,
        sfx=[{"kind": "ting"}],
    ),

    # s26_cards_culture (cue 120..123)
    L.vn(
        120, 123,
        bg="scenes/background/bg_riverside_sunset.webp",
        sprite="smile.png",
        board=cards(
            "Văn hóa Nhật: 「タメ口{ぐち}」",
            [
                ("タメ口{ぐち}でいいよ", "Chờ người trên cho phép trước", "🤝", 121),
                ("日記{にっき}・新聞{しんぶん}", "Nhật ký, báo chí (thể thường)", "📰", 122),
            ],
        ),
        overlay=OVERLAY.LUMINOUS_RIBBON,
        sfx=[{"kind": "ethereal_swell"}],
        accent=ACCENT.BADGE_HEART,
        accent_at=L.audio.at(123),
        accent_duration=2.4,
    ),

    # s27_vn_challenge (cue 124..130)
    L.vn(
        124, 130,
        bg=BG.LOUNGE,
        sprite="clap.png",
        bubbles={
            124: ("あなたの番{ばん}です！", "2 câu thử thách giao tiếp mở!"),
            125: ("冬休{ふゆやす}み、どうするの？", "Trả lời trong 6 giây nhé!"),
            127: ("きのう、忙{いそが}しかった？", "Trả lời trong 6 giây nhé!"),
            128: ("第{だい}20課{か} クリア！", "Chúc mừng bạn đã nắm vững Bài 20!"),
            130: ("コメントで教{おし}えてね！", "Hẹn gặp lại ở bài sau!"),
        },
        overlay=OVERLAY.BOKEH_WARM,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.CONFETTI_BURST,
        accent_at=L.audio.at(128),
        accent_duration=2.6,
    ),
]

L.save(scenes, check=True, strict=True)

short(
    L,
    start=(63, 64),
    grammar={
        "cue": 65,
        "title": "Câu hỏi thân mật: Bỏ 「か・だ」",
        "parts": [
            ("暇{ひま}ですか", "Lịch sự", "pink"),
            ("「か・だ」なし", "Bỏ ka và da", "sky"),
            ("暇{ひま}？↗", "Lên giọng", "mint"),
        ],
        "join": "→",
        "result": ("あした暇{ひま}？", "Mai rảnh chứ?"),
        "note": "Trả lời: 「うん」(Ừ) / 「ううん」(Không).",
    },
    examples=[
        ("あした暇{ひま}？――うん、暇{ひま}だよ。", "Mai rảnh không? — Ừ, rảnh đấy.", 66),
        ("コーヒー飲{の}む？――ううん、飲{の}まない。", "Uống cà phê không? — Không uống.", 67),
    ],
    bg=BG.CAFE_BG,
    sprite="pointing.png",
    examples_title="Ví dụ nói thân mật",
)
