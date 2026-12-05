import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

# Thống nhất trang phục casual cho cả 3 nhân vật (cô Izumi, Fumi, Hana).
CAST["ふみ"] = "cast/fumi/fumi_casual/O01_"
CAST["はな"] = "cast/hana/hana_casual/O01_"

L = Lesson(__file__, outfit="izumi_casual", warn_script=True)

L.intro(
    title="第19課 登ったことがあります",
    subtitle="N5 文法・会話",
    text="「富士山{ふじさん}に登{のぼ}りましたことがあります」。どこがおかしいでしょうか？",
    translation="Nói 'từng leo núi Phú Sĩ' là 'noborimashita koto ga arimasu', sai ở chỗ nào nhỉ?",
    sprite="surprised.png",
    video_bg="video/hooks/16x9/hook_tokyo_morning_commute.mp4",
    save=True,
)
L.outro(
    title="また次の授業で！",
    subtitle="復習しよう",
    text="今日{きょう}の「た形{けい}」と経験{けいけん}の文{ぶん}、ぜひ声{こえ}に出{だ}して使{つか}ってみてくださいね！",
    translation="Hãy đọc to và dùng thử thể 'ta' cùng mẫu kể trải nghiệm hôm nay nhé!",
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
                "第{だい}19課{か} 登{のぼ}った！",
                subtitle="❌ 登{のぼ}りましたことがあります → ⭕ 登{のぼ}ったことがあります",
            ),
            BG.STATION_BG,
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
        bg=BG.CAFE_BG,
        sprite="pointing.png",
        board=kaiwa(
            "経験{けいけん}を話{はな}そう",
            [
                (WHO["3"], "昔{むかし}のことだから「ました」でいいんじゃないですか？", "Chuyện ngày xưa dùng 'mashita' được mà?", 2),
                (WHO["2"], "経験{けいけん}を言{い}う時{とき}は、特別{とくべつ}な形{かたち}だよ。先生{せんせい}！", "Kể trải nghiệm phải đổi sang dạng riêng đấy!", 3),
                (WHO["1"], "いい疑問{ぎもん}ですね！今日{きょう}は「た形{けい}」の第{だい}19課{か}です。", "Câu hỏi hay! Hôm nay học thể 'ta' Bài 19 nhé.", 4),
                (WHO["2"], "はなさん、富士山{ふじさん}に登{のぼ}ったことがありますか。", "Hana đã từng leo núi Phú Sĩ bao giờ chưa?", 6),
                (WHO["3"], "はい！去年{きょねん}登{のぼ}りました。だんだん寒{さむ}くなりましたよ。", "Rồi ạ! Năm ngoái em leo, trời lạnh dần lên đấy.", 7),
            ],
            reveal=True,
        ),
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        sfx=[{"kind": "camera_shutter"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(4),
        accent_duration=2.4,
    ),

    # s03_vn_why (cue 8..11) — chỉ cô Izumi và Hana đối thoại
    L.vn(
        8, 11,
        bg=BG.CLASS,
        sprite="pointing.png",
        bubbles={
            9: ("「ました」vs「た形{けい}」", "Một lần cụ thể vs Mảnh ghép"),
            10: ("経験{けいけん}・休日{きゅうじつ}・変化{へんか}", "3 mẫu cần dùng thể た"),
            11: ("第{だい}19課{か}の言葉{ことば}", "Xem từ vựng ngay nhé!"),
        },
        overlay=OVERLAY.WASHI_PAPER,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_QUESTION,
        accent_at=L.audio.at(8),
        accent_duration=2.4,
    ),

    # s04_cards_vocab1 (cue 12..16)
    L.vn(
        12, 16,
        bg=BG.SHRINE,
        sprite="smile.png",
        board=cards(
            "大切{たいせつ}な動詞{どうし}・名詞{めいし}",
            [
                ("登{のぼ}ります", "Leo núi, lên", "⛰️", 13),
                ("泊{と}まります", "Trọ, ở lại", "🏨", 13),
                ("掃除{そうじ}します", "Dọn dẹp", "🧹", 14),
                ("洗濯{せんたく}します", "Giặt giũ", "🧺", 14),
                ("練習{れんしゅう}します", "Luyện tập", "🎯", 15),
                ("相撲{すもう}・お茶{ちゃ}", "Vật Sumo / Trà đạo", "🍵", 15),
            ],
        ),
        overlay={"kind": "progress_pill", "total": 6},
        sfx=[{"kind": "pop"}],
    ),

    # s05_vn_vocab2 (cue 17..21)
    L.vn(
        17, 21,
        bg="imeji-images/minna19_street_winter.png",
        sprite="pointing.png",
        danmaku={
            18: [("眠{ねむ}い", "buồn ngủ"), ("強{つよ}い ↔ 弱{よわ}い", "mạnh ↔ yếu")],
            19: [("だんだん・もうすぐ", "dần dần / sắp"), ("一度{いちど}も〜ない", "chưa một lần nào")],
        },
        bubbles={
            17: ("状態{じょうたい}・副詞{ふくし}", "Từ chỉ trạng thái & phó từ"),
            18: ("体{からだ}の調子{ちょうし}", "Tình trạng sức khỏe"),
            20: ("一度{いちど}も ＋ ありません", "Luôn đi với phủ định!"),
            21: ("言葉{ことば} OK!", "Vào ngữ pháp nhé!"),
        },
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(20),
        accent_duration=2.4,
    ),

    # s06_compare_ta_form (cue 22..24)
    L.conv(
        _scene(
            compare(
                "て形{けい}から た形{けい}へ",
                "て形{けい}（第{だい}14課{か}）",
                ["書{か}[[いて]]", "飲{の}[[んで]]", "食{た}べ[[て]]・し[[て]]"],
                "た形{けい}（第{だい}19課{か}）",
                ["書{か}[[いた]]", "飲{の}[[んだ]]", "食{た}べ[[た]]・し[[た]]"],
                left_tone="sky",
                right_tone="pink",
            ),
            BG.SEMINAR,
            sprite="confident.png",
        ),
        22, 24,
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.SWAP_ARROWS,
        accent_at=L.audio.at(23),
        accent_duration=2.4,
    ),

    # s07_chalk_ta_trap (cue 25..27)
    L.vn(
        25, 27,
        bg=BG.CLASS,
        sprite="pointing.png",
        board=chalkboard(
            "気{き}をつける た形{けい}",
            "[[て]] → [[た]] ／ [[で]] → [[だ]]",
            meaning="❌ 行{い}いた → ⭕ [[行{い}った]]",
            note="飲{の}んで → 飲{の}[[んだ]]",
        ),
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "chalk"}],
        accent=ACCENT.BADGE_SWEAT,
        accent_at=L.audio.at(26),
        accent_duration=2.4,
    ),

    # s08_vn_ink_ta (cue 28..31) — chỉ cô Izumi giảng trên bảng đen
    L.vn(
        28, 31,
        bg=BG.CLASS,
        sprite="pointing.png",
        ink=chalk(
            ("write", "1. 書く ： 書いた", L.audio.at(28)),
            ("write", "2. 飲む ： 飲んだ", L.audio.at(29)),
            ("write", "3. 行く ： 行った", L.audio.at(30)),
        ),
        bubbles={
            31: ("た形{けい} OK!", "Luyện đổi nhanh nhé!"),
        },
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "chalk"}],
    ),

    # s09_drills_ta_attach (cue 32..40)
    L.vn(
        32, 40,
        bg=BG.DESK,
        sprite="happy.png",
        board=drills(
            "た形{けい}に変{か}えよう",
            [
                ("登{のぼ}ります", "→ 登{のぼ}った", 33),
                ("泊{と}まります", "→ 泊{と}まった", 35),
                ("呼{よ}びます", "→ 呼{よ}んだ", 37),
                ("来{き}ます", "→ 来{き}た", 39),
            ],
            mode="attach",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAR,
        accent_at=L.audio.at(40),
        accent_duration=2.2,
    ),

    # s10_grammar_koto (cue 41..45) — cô Izumi giảng 1 mình (cũng dùng cho Short)
    L.conv(
        _scene(
            grammar(
                "Vた ことがあります",
                parts=[
                    ("Vた形{けい}", "Kinh nghiệm", "pink"),
                    ("こと", "Việc đã qua", "sky"),
                    ("があります", "Có", "mint"),
                ],
                join="+",
                result=("登{のぼ}ったことがあります", "Đã từng leo (❌ 登りました)"),
                note="否定{ひてい}：一度{いちど}も Vた ことがありません",
                background=BG.STATION_BG,
            ),
            BG.STATION_BG,
            sprite="pointing.png",
        ),
        41, 45,
        overlay=OVERLAY.GOD_RAY,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(43),
        accent_duration=2.4,
    ),

    # s11_image_experiences (cue 46..48)
    L.conv(
        _scene(
            image_scene(
                "日本{にほん}での経験{けいけん}",
                [
                    ("imeji-images/minna19_sumo.webp", "相撲{すもう}を見{み}たことがあります"),
                    ("imeji-images/minna19_fujisan.webp", "富士山{ふじさん}に登{のぼ}ったことがあります"),
                ],
            ),
            BG.PARK,
            sprite="happy.png",
        ),
        46, 48,
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        sfx=[{"kind": "camera_shutter"}],
        accent=ACCENT.BADGE_HEART,
        accent_at=L.audio.at(47),
        accent_duration=2.4,
    ),

    # s12_compare_koto_vs_mashita (cue 49..52)
    L.conv(
        _scene(
            compare(
                "経験{けいけん} と 過去{かこ}の出来事{できごと}",
                "経験{けいけん}：[[たことがあります]]",
                [
                    "人生{じんせい}のスタンプ",
                    "時間{じかん}は言{い}わない",
                    "富士山{ふじさん}に登{のぼ}ったことがあります",
                ],
                "出来事{できごと}：[[ました]]",
                [
                    "ある日{ひ}の事実{じじつ}",
                    "去年{きょねん}・きのう等{など}",
                    "二年{にねん}前{まえ}に 登{のぼ}りました",
                ],
                left_tone="pink",
                right_tone="sky",
            ),
            BG.LOUNGE,
            sprite="pointing.png",
        ),
        49, 52,
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "pop"}],
    ),

    # s13_chart_survey (cue 53..55)
    L.conv(
        _scene(
            chart(
                "何{なに}をしたことがありますか",
                [
                    ("富士山{ふじさん}に登{のぼ}る", 25, "sky"),
                    ("相撲{すもう}を見{み}る", 20, "pink"),
                    ("温泉{おんせん}に泊{と}まる", 40, "sun"),
                    ("お茶{ちゃ}を習{なら}う", 15, "mint"),
                ],
                kind="bar",
                highlight=2,
                unit="%",
            ),
            BG.CAFE_BG,
            sprite="smile.png",
        ),
        53, 55,
        overlay=OVERLAY.WASHI_PAPER,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAR,
        accent_at=L.audio.at(54),
        accent_duration=2.2,
    ),

    # s14_compare_te_vs_tari (cue 56..58)
    L.conv(
        _scene(
            compare(
                "「て形{けい}」と「〜たり」",
                "第{だい}16課{か}：[[て形{けい}]]",
                [
                    "順番{じゅんばん}どおり（1→2）",
                    "全部{ぜんぶ}つながる",
                    "買{か}って、帰{かえ}ります",
                ],
                "第{だい}19課{か}：[[〜たり]]",
                [
                    "代表{だいひょう}だけ例{れい}に出{だ}す",
                    "順番{じゅんばん}はバラバラ",
                    "見{み}たり、買{か}ったりします",
                ],
                left_tone="sky",
                right_tone="sun",
                left_style="sequence",
                right_style="scatter",
            ),
            BG.SAKURA_WALK,
            sprite="pointing.png",
        ),
        56, 58,
        overlay=OVERLAY.MAGICAL_TRANSITION,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_QUESTION,
        accent_at=L.audio.at(56),
        accent_duration=2.4,
    ),

    # s15_grammar_tari (cue 59..62)
    L.conv(
        _scene(
            grammar(
                "V1たり、V2たり します",
                parts=[
                    ("V1た+り", "Việc 1", "pink"),
                    ("V2た+り", "Việc 2", "sky"),
                    ("します", "Chia thì ở đây", "mint"),
                ],
                join="+",
                result=("掃除{そうじ}したり、洗濯{せんたく}したりします", "Làm những việc như dọn dẹp, giặt giũ"),
                note="過去{かこ}：〜しました ／ 希望{きぼう}：〜したいです",
                background=BG.DESK2,
            ),
            BG.DESK2,
            sprite="confident.png",
        ),
        59, 62,
        overlay={"kind": "progress_pill", "total": 3},
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(61),
        accent_duration=2.4,
    ),

    # s16_chalk_narimasu (cue 63..66)
    L.vn(
        63, 66,
        bg=BG.SNOWY,
        sprite="pointing.png",
        board=chalkboard(
            "〜く ／ 〜に なります",
            "いA：〜[[く]] なります\nなA・N：〜[[に]] なります",
            meaning="Trở nên / Trở thành (từ A sang B)",
            note="例外{れいがい}：いい → [[よく]] なります",
        ),
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "chalk"}],
    ),

    # s17_vn_ink_naru (cue 67..70) — chỉ cô Izumi giảng trên bảng đen
    L.vn(
        67, 70,
        bg=BG.CLASS,
        sprite="pointing.png",
        ink=chalk(
            ("write", "1. 寒い ： 寒くなる", L.audio.at(67)),
            ("write", "2. 元気 ： 元気になる", L.audio.at(68)),
            ("write", "3. いい ： よくなる", L.audio.at(69)),
        ),
        bubbles={
            70: ("3つの文型{ぶんけい} OK!", "Luyện phản xạ 5 giây!"),
        },
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "chalk"}],
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(67),
        accent_duration=2.4,
    ),

    # s18_drills_quick_quiz (cue 71..80)
    L.vn(
        71, 80,
        bg=BG.DESK,
        sprite="cheer.png",
        board=drills(
            "5秒{ごびょう}で文{ぶん}を作{つく}ろう",
            [
                ("北海道{ほっかいどう}・行{い}く（経験{けいけん}）", "→ 北海道{ほっかいどう}へ行{い}ったことがあります", 72, 73),
                ("京都{きょうと}・お寺{てら}・お茶{ちゃ}", "→ 京都{きょうと}でお寺{てら}を見{み}たりお茶{ちゃ}を飲{の}んだりします", 74, 75),
                ("日本語{にほんご}・上手{じょうず}・なる", "→ 日本語{にほんご}が上手{じょうず}になりました", 76, 77),
                ("体{からだ}の調子{ちょうし}・いい・なる", "→ 体{からだ}の調子{ちょうし}がよくなりました", 78, 79),
            ],
            mode="quiz",
        ),
        overlay={"kind": "progress_pill", "total": 4},
        sfx=[{"kind": "ting"}],
        accent=ACCENT.TIMER_RING,
        accent_at=L.audio.at(72),
        accent_duration=5.0,
    ),

    # s19_vn_lead_step1 (cue 81) — chỉ cô Izumi
    L.vn(
        81, 81,
        bg=BG.CAFE,
        sprite="smile.png",
        bubbles={
            81: ("ステップ1：聞{き}こう", "Nghe trọn vẹn hội thoại"),
        },
        overlay={**OVERLAY.LINE_BADGE, "label": "会話"},
        sfx=[{"kind": "whoosh"}],
    ),

    # s20_dialogue_step1 (cue 82..89) — Fumi & Hana, không đặt sprite cô Izumi
    L.conv(
        L.dialogue(
            82, 89,
            background=BG.CAFE_BG,
            title="冬{ふゆ}の休{やす}みとダイエット",
        ),
        82, 89,
        overlay=OVERLAY.BOKEH_WARM,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.AUDIO_WAVE,
        accent_at=L.audio.at(82),
        accent_duration=2.6,
    ),

    # s21_drills_step2_shadow (cue 90..94)
    L.vn(
        90, 94,
        bg=BG.CLASS,
        sprite="listening.png",
        board=drills(
            "ステップ2：まねして言{い}おう",
            [
                ("もうすぐ冬{ふゆ}ですね。", "寒{さむ}くなりましたね。", 91),
                ("冬{ふゆ}の山{やま}に", "登{のぼ}ったことがありません。", 92),
                ("アニメを見{み}たり、", "お菓子{かし}を作{つく}ったりします。", 93),
                ("ダイエットは、", "あしたから頑張{がんば}ります！", 94),
            ],
            mode="attach",
        ),
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.MIC_SPEAK,
        accent_at=L.audio.at(91),
        accent_duration=3.2,
    ),

    # s22_vn_lead_step3 (cue 95..96) — chỉ cô Izumi
    L.vn(
        95, 96,
        bg=BG.LOUNGE,
        sprite="confident.png",
        bubbles={
            95: ("ステップ3：実践{じっせん}", "Bước 3: Đóng vai thực chiến!"),
            96: ("あなたは「はな」役{やく}", "Đóng vai Hana trả lời trong 5s!"),
        },
        overlay={**OVERLAY.NEXT_STOP_HUD, "label": "Step 3: Roleplay"},
        sfx=[{"kind": "whoosh"}],
    ),

    # s23_drills_step3_roleplay (cue 97..103)
    L.vn(
        97, 103,
        bg=BG.PARK,
        sprite="cheer.png",
        board=drills(
            "ステップ3：なりきり会話{かいわ}",
            [
                ("相撲{すもう}・見{み}た？", "→ いいえ、一度{いちど}もありません", 97, 98),
                ("日曜日{にちようび}・何{なに}？", "→ 本{ほん}を読{よ}んだり散歩{さんぽ}したりします", 99, 100),
                ("日本語{にほんご}・どう？", "→ おかげさまで上手{じょうず}になりました", 101, 102),
            ],
            mode="quiz",
        ),
        overlay={"kind": "progress_pill", "total": 3},
        sfx=[{"kind": "ting"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(102),
        accent_duration=2.4,
    ),

    # s24_vn_lead_practice (cue 104..105)
    L.vn(
        104, 105,
        bg=BG.SEMINAR,
        sprite="pointing.png",
        bubbles={
            104: ("クイズに挑戦{ちょうせん}！", "Thử thách 3 câu trắc nghiệm"),
            105: ("ひっかけ注意{ちゅうい}！", "Cẩn thận bẫy Bài 19 nhé!"),
        },
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "whoosh"}],
    ),

    # s25_practice_quiz (cue 106..111) — 3 câu trắc nghiệm JLPT N5, chỉ cô Izumi
    L.conv(
        _scene(
            L.practice(
                106, 107,
                question="富士山{ふじさん}に（　）ことがあります。",
                options=["登{のぼ}りました", "登{のぼ}った", "登{のぼ}る", "登{のぼ}って"],
                answer=1,
                explain="「ことがあります」の前{まえ}はた形{けい}：「登{のぼ}った」",
                delay=round(L.audio.utterance(106).duration_s, 1),
                title="クイズ 1/3：第{だい}19課{か}",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        106, 107,
        sfx=[{"kind": "ting"}],
    ),
    L.conv(
        _scene(
            L.practice(
                108, 109,
                question="松田{まつだ}さんは休{やす}みの日{ひ}に、うちで本{ほん}を読{よ}んだり、音楽{おんがく}を（　）します。",
                options=["聞{き}いて", "聞{き}きます", "聞{き}いた", "聞{き}いたり"],
                answer=3,
                explain="「〜たり、〜たりします」：動詞{どうし}を二{ふた}つとも「たり」に！",
                delay=round(L.audio.utterance(108).duration_s, 1),
                title="クイズ 2/3：第{だい}19課{か}",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        108, 109,
        sfx=[{"kind": "ting"}],
    ),
    L.conv(
        _scene(
            L.practice(
                110, 111,
                question="電車{でんしゃ}の切符{きっぷ}が去年{きょねん}より（　）なりました。",
                options=["高{たか}い", "高{たか}く", "高{たか}いに", "高{たか}くて"],
                answer=1,
                explain="い形容詞{けいようし}＋なります：「い」を「く」に（高{たか}く）！",
                delay=round(L.audio.utterance(110).duration_s, 1),
                title="クイズ 3/3：第{だい}19課{か}",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        110, 111,
        sfx=[{"kind": "ting"}],
    ),

    # s26_cards_culture (cue 112..115)
    L.vn(
        112, 115,
        bg=BG.SHRINE,
        sprite="smile.png",
        board=cards(
            "日本{にほん}の伝統{でんとう}と挨拶{あいさつ}",
            [
                ("相撲{すもう}・茶道{さどう}", "Võ sĩ Sumo & Trà đạo Nhật", "🥋", 113),
                ("おかげさまで・まだまだです", "Đáp khiêm nhường khi được khen", "🙇", 114),
            ],
        ),
        overlay=OVERLAY.LUMINOUS_RIBBON,
        sfx=[{"kind": "ethereal_swell"}],
        accent=ACCENT.BADGE_HEART,
        accent_at=L.audio.at(114),
        accent_duration=2.4,
    ),

    # s27_vn_challenge (cue 116..122)
    L.vn(
        116, 122,
        bg=BG.LOUNGE,
        sprite="clap.png",
        bubbles={
            116: ("あなたの番{ばん}です！", "2 câu thử thách giao tiếp mở!"),
            117: ("日本{にほん}で何{なに}をした？", "Trả lời to trong 6 giây!"),
            119: ("休{やす}みの日{ひ}は何{なに}をする？", "Trả lời to trong 6 giây!"),
            120: ("第{だい}19課{か} クリア！", "Trải nghiệm・Liệt kê・Biến đổi"),
            122: ("コメントで教{おし}えてね！", "Hẹn gặp lại ở bài sau!"),
        },
        overlay=OVERLAY.BOKEH_WARM,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.CONFETTI_BURST,
        accent_at=L.audio.at(120),
        accent_duration=2.6,
    ),
]

L.save(scenes, check=True, strict=True)

short(
    L,
    start=(41, 42),
    grammar={
        "cue": 43,
        "title": "Vた ことがあります",
        "parts": [
            ("Vた形{けい}", "Thể ta", "pink"),
            ("こと", "Kinh nghiệm", "sky"),
            ("があります", "Đã từng", "mint"),
        ],
        "join": "+",
        "result": ("登{のぼ}ったことがあります", "❌ 登りました"),
        "note": "否定{ひてい}：一度{いちど}も Vた ことがありません",
    },
    examples=[
        ("富士山{ふじさん}に登{のぼ}ったことがあります", "Tôi đã từng leo núi Phú Sĩ", 44),
        ("一度{いちど}も登{のぼ}ったことがありません", "Tôi chưa từng leo lần nào", 45),
    ],
    bg=BG.STATION_BG,
    sprite="pointing.png",
    examples_title="経験{けいけん}の例{れい}",
)
