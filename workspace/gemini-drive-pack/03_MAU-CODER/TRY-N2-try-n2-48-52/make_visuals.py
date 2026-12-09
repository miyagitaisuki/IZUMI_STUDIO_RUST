import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

# Thống nhất 1 trang phục casual cho cả 3 nhân vật (cô Izumi, Fumi, Hana).
CAST["ふみ"] = "cast/fumi/fumi_casual/O01_"
CAST["はな"] = "cast/hana/hana_casual/O01_"

L = Lesson(__file__, outfit="izumi_casual", warn_script=True)

L.intro(
    title="TRY! N2 第{だい}6課{か}（48〜52）",
    subtitle="苦労{くろう}した5年間{ごねんかん} (1)｜Ngữ pháp & Hội thoại N2",
    text="急{いそ}いで送{おく}ったばかりに…こんな後悔{こうかい}、日本語{にほんご}でどう言{い}うでしょうか？",
    translation="'Chỉ tại vội vàng gửi đi mà...' — Nỗi hối tiếc và cách động viên bạn bè trong tiếng Nhật nói thế nào nhỉ?",
    sprite="surprised.png",
    video_bg="scenes/intro/camera_moving_across_study_desk_b0533230.mp4",
    save=True,
)
L.outro(
    title="Ôn tập nối tiếp 53〜59 nhé!",
    subtitle="TRY! N2 Bài 6 phần (1) hoàn tất",
    text="今日{きょう}の48番{ばん}から52番{ばん}、ぜひ会話{かいわ}で声{こえ}に出{だ}して使{つか}ってみてくださいね！",
    translation="Hãy thử nói to và áp dụng ngay 5 mẫu ngữ pháp 48 đến 52 hôm nay vào hội thoại nhé!",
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


def _highlight_dialogue(spec, patterns):
    """Wrap taught grammar patterns in [[...]] so Dialogue renders them in red."""
    for ln in spec.get("lines", []):
        txt = ln.get("text", "")
        for pat in patterns:
            if pat in txt and f"[[{pat}]]" not in txt:
                txt = txt.replace(pat, f"[[{pat}]]")
        ln["text"] = txt
    return spec


scenes = [
    # s01_title_hook (0..1)
    L.conv(
        _scene(
            title_card(
                "Bài 6 (1): 48〜52",
                subtitle="Kể chuyện khó khăn & động viên bạn bè",
            ),
            "scenes/background/modern_japanese_office_interior___072c8801.webp",
            sprite="surprised.png",
            badge="TRY! N2",
        ),
        0, 1,
        overlay=OVERLAY.IMPACT_FLASH,
        sfx=[{"kind": "impact_flash_hit"}],
        accent=ACCENT.BADGE_SWEAT,
        accent_at=L.audio.at(0),
        accent_duration=2.2,
    ),

    # s02_kaiwa_intro (2..5)
    L.vn(
        2, 5,
        bg="scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
        sprite="happy.png",
        board=kaiwa(
            "Tình huống mở bài",
            [
                (WHO["3"], "急{いそ}いで送{おく}った[[ばかりに]]…もう二度{にど}と急{いそ}ぐ[[もんか]]！", "Chỉ tại vội vàng gửi đi… quyết không vội nữa!", 2),
                (WHO["2"], "今{いま}さら悩{なや}む[[ことはない]]よ。取{と}り消{け}しできたんでしょ？", "Giờ không cần lo đâu. Thu hồi kịp rồi mà?", 3),
                (WHO["1"], "今{いま}の会話{かいわ}、もう第{だい}6課{か}の文法{ぶんぽう}だらけですね！", "Mới mấy câu đã toàn ngữ pháp Bài 6 rồi!", 4),
                (WHO["1"], "48番{ばん}〜52番{ばん}、各{かく}3つの場面{ばめん}で学{まな}びましょう。", "Học mẫu 48〜52 qua 3 tình huống nhé!", 5),
            ],
            reveal=True,
        ),
        overlay=OVERLAY.SUNBEAM_DIAGONAL,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(4),
        accent_duration=2.4,
    ),

    # s03_grammar_48 (6..7)
    L.conv(
        _scene(
            grammar(
                "Mẫu 48: Chỉ vì ~ 「～ばかりに」",
                parts=[
                    ("普通形{ふつうけい}", "Thể thường", "pink"),
                    ("なAな／Nな", "Danh/Tính na", "sky"),
                    ("ばかりに", "Chỉ vì...", "sun"),
                ],
                join="+",
                result=("悪{わる}い結果{けっか}", "Hối tiếc đáng tiếc"),
                note="Nặng sắc thái hối tiếc hơn 「～せいで」.",
                background=BG.CLASS,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        6, 7,
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(7),
        accent_duration=2.4,
    ),

    # s04_vn_48_1 (8..14)
    L.vn(
        8, 14,
        bg="scenes/background/cozy_japanese_cafe_interior_illu__66a2b50f.webp",
        sprite="happy.png",
        board=kaiwa(
            "Tình huống 1: Đặt nhầm 100 hộp sữa",
            [
                (WHO["2"], "店{みせ}の倉庫{そうこ}が牛乳{ぎゅうにゅう}だらけだけど、何事{なにごと}？", "Kho quán toàn sữa bò, chuyện gì vậy?", 9),
                (WHO["3"], "ゼロを1つ多{おお}く打{う}った[[ばかりに]]、100本{ぽん}届{とど}いちゃって…。", "Tại gõ dư một số 0 mà 100 hộp giao tới...", 10),
                (WHO["2"], "今日{きょう}は全員{ぜんいん}ミルク三昧{ざんまい}だ。", "Hôm nay cả quán uống sữa ngập tràn rồi.", 11),
                (WHO["3"], "笑{わら}う[[ことはない]]でしょ！店長{てんちょう}に謝{あやま}ってくるよ。", "Đừng cười nữa! Để em đi xin lỗi đây.", 12),
                (WHO["2"], "一緒{いっしょ}に謝{あやま}ってあげるから元気{げんき}出{だ}して。", "Anh đi xin lỗi cùng cho, tươi tỉnh lên.", 13),
            ],
            reveal=True,
        ),
        danmaku={
            9: ("倉庫{そうこ}", "Nhà kho"),
            11: ("三昧{ざんまい}", "Thỏa thích / ngập tràn"),
        },
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(10),
        accent_duration=2.4,
    ),

    # s05_chalk_48_2 (15..20)
    L.vn(
        15, 20,
        bg="scenes/background/school_library_background_illust__32b81220.webp",
        sprite="pointing.png",
        board=chalkboard(
            "Mẫu 48: Tình huống 2 & Lưu ý",
            "寝坊{ねぼう}した[[ばかりに]]、聴解{ちょうかい}を逃{のが}した。",
            meaning="Chỉ vì ngủ quên mà lỡ mất phần nghe hiểu.",
            note="Cấm dùng cho kết quả tốt: 「合格{ごうかく}したばかりに」 ❌",
        ),
        danmaku={17: ("聴解{ちょうかい}", "Nghe hiểu")},
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAMP_NG,
        accent_at=L.audio.at(20),
        accent_duration=2.4,
    ),

    # s06_kaiwa_48_3 (21..27)
    L.vn(
        21, 27,
        bg=BG.RAINY,
        sprite="pointing.png",
        board=kaiwa(
            "Tình huống 3: Trời mưa hủy lịch chụp",
            [
                (WHO["3"], "新{あたら}しいカメラを買{か}ったのに、外{そと}は土砂降{どしゃぶ}りだよ。", "Mua máy mới mà ngoài trời mưa như trút.", 22),
                (WHO["2"], "台風{たいふう}が近{ちか}づいている[[ばかりに]]、撮影{さつえい}会{かい}も中止{ちゅうし}だって。", "Tại bão đến gần mà buổi chụp cũng hủy.", 23),
                (WHO["3"], "運{うん}が悪{わる}い[[ばかりに]]最悪{さいあく}だよ。", "Đúng là đen đủi hết chỗ nói.", 24),
                (WHO["2"], "カフェでケーキの撮影{さつえい}大会{たいかい}に切{き}り替{か}えようよ。", "Đổi sang chụp bánh ngọt ở quán cà phê đi!", 25),
                (WHO["3"], "それならおいしいし最高{さいこう}だね！", "Thế thì vừa ngon vừa hết ý luôn!", 26),
            ],
            reveal=True,
        ),
        danmaku={22: ("土砂降{どしゃぶ}り", "Mưa như trút nước")},
        overlay=OVERLAY.LINE_BADGE,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_SIGH,
        accent_at=L.audio.at(24),
        accent_duration=2.2,
    ),

    # s07_vn_49_intro (28..30)
    L.vn(
        28, 30,
        bg=BG.CLASS,
        sprite="pointing.png",
        board=chalkboard(
            "Mẫu 49: Không cần 「～ことはない」",
            "V辞書形{じしょけい} ＋ [[ことはない／こともない]]",
            meaning="Không cần thiết phải ~ / Không làm ~ cũng được",
            note="Trấn an, động viên nhẹ nhàng; đi với động từ thể từ điển.",
        ),
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_QUESTION,
        accent_at=L.audio.at(28),
        accent_duration=2.2,
    ),

    # s08_kaiwa_49_1 (31..37)
    L.vn(
        31, 37,
        bg=BG.SEMINAR,
        sprite="smile.png",
        board=kaiwa(
            "Tình huống 1: Động viên trước giờ thi",
            [
                (WHO["3"], "緊張{きんちょう}でお腹{なか}が痛{いた}くなってきたよ…。", "Em hồi hộp tới mức đau bụng luôn rồi...", 32),
                (WHO["2"], "そんなにおびえる[[ことはない]]よ。準備{じゅんび}は完璧{かんぺき}なんだから。", "Không việc gì phải sợ. Chuẩn bị hoàn hảo rồi.", 33),
                (WHO["3"], "質問{しつもん}に答{こた}えられなかったらどうしよう。", "Nhỡ không trả lời được câu hỏi thì sao ạ?", 34),
                (WHO["2"], "完璧{かんぺき}を目{め}指{ざ}す[[ことはない]]さ。笑顔{えがお}で話{はな}せば大丈夫{だいじょうぶ}！", "Không cần hoàn hảo đâu. Cứ cười tự tin là ổn!", 35),
                (WHO["3"], "深呼吸{しんこきゅう}して、落{お}ち着{つ}いて話{はな}してみるね。", "Em hít thở sâu rồi bình tĩnh nói thử xem ạ.", 36),
            ],
            reveal=True,
        ),
        danmaku={33: ("おびえる", "Sợ hãi, run sợ")},
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_HEART,
        accent_at=L.audio.at(35),
        accent_duration=2.4,
    ),

    # s09_vn_49_2 (38..43)
    L.vn(
        38, 43,
        bg="scenes/background/bg_japanese_bookstore.webp",
        sprite="happy.png",
        board=kaiwa(
            "Tình huống 2: Núi sách ở hiệu sách",
            [
                (WHO["2"], "かごの中{なか}が参考書{さんこうしょ}で山盛{やまも}りになってるけど！", "Giỏ hàng chất thành núi sách tham khảo rồi!", 39),
                (WHO["3"], "棚{たな}の本{ほん}を全部{ぜんぶ}買{か}おうと思{おも}って！", "Em định mua hết cả kệ sách luôn đấy!", 40),
                (WHO["2"], "そんなに買{か}う[[こともない]]よ。まず1冊{いっさつ}をしっかりやりなよ。", "Không cần mua nhiều thế đâu. Làm kỹ 1 cuốn đã.", 41),
                (WHO["3"], "お財布{さいふ}の中{なか}も軽{かる}くなっちゃうもんね。", "Ví tiền cũng nhẹ hẫng đi mất thật.", 42),
            ],
            reveal=True,
        ),
        danmaku={39: ("山盛{やまも}り", "Chất cao như núi")},
        overlay=OVERLAY.LINE_BADGE,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(39),
        accent_duration=2.2,
    ),

    # s10_compare_49_3 (44..49)
    L.conv(
        _scene(
            compare(
                "Phân biệt 「ことはない」 vs 「なくてもいい」",
                "「～ことはない」",
                [
                    "Khuyên nhủ, động viên bạn bè",
                    "Sắc thái nhẹ nhàng, an ủi",
                    "Tránh nói với cấp trên",
                ],
                "「～なくてもいい」",
                [
                    "Cho phép, miễn nghĩa vụ",
                    "Khách quan, trung tính",
                    "Dùng được rộng hơn",
                ],
                left_tone="sky",
                right_tone="sun",
            ),
            BG.WORKSPACE,
            sprite="pointing.png",
        ),
        44, 49,
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.SWAP_ARROWS,
        accent_at=L.audio.at(48),
        accent_duration=2.4,
    ),

    # s11_grammar_50 (50..51)
    L.conv(
        _scene(
            grammar(
                "Mẫu 50: So với ~ 「～に比{くら}べて」",
                parts=[
                    ("名詞{めいし}", "Danh từ mốc", "pink"),
                    ("に比{くら}べて", "So với...", "sky"),
                ],
                join="+",
                result=("違{ちが}いを対比{たいひ}", "So sánh chênh lệch"),
                note="Giống 「～より」 nhưng đối chiếu rõ 2 đối tượng hơn.",
                background=BG.CLASS,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        50, 51,
        overlay=OVERLAY.GRID_NOTEBOOK,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(51),
        accent_duration=2.2,
    ),

    # s12_kaiwa_50_1 (52..58)
    L.vn(
        52, 58,
        bg="scenes/background/bg_school_hallway.webp",
        sprite="smile.png",
        board=kaiwa(
            "Tình huống 1: Tiến bộ so với năm ngoái",
            [
                (WHO["2"], "最近{さいきん}ニュースを聞{き}き取{と}れるようになったよね。", "Dạo này em nghe hiểu tin tức rồi nhỉ.", 53),
                (WHO["3"], "去年{きょねん}[[に比{くら}べて]]語彙{ごい}が増{ふ}えたおかげかも！", "Nhờ vốn từ tăng so với năm ngoái đấy ạ!", 54),
                (WHO["2"], "去年{きょねん}は3単語{たんご}に1回{いっかい}「えっ？」って聞{き}き返{かえ}してたもんね。", "Năm ngoái cứ 3 từ lại hỏi 'hả?' một lần.", 55),
                (WHO["3"], "昔{むかし}[[と比{くら}べて]]いじわる言{い}わないでくださいよ！", "Đừng đem chuyện xưa ra trêu em nữa!", 56),
                (WHO["2"], "すごく上達{じょうたつ}したって褒{ほ}めたんだよ。", "Anh đang khen em tiến bộ vượt bậc đấy.", 57),
            ],
            reveal=True,
        ),
        danmaku={
            54: ("語彙{ごい}", "Vốn từ vựng"),
            57: ("上達{じょうたつ}", "Tiến bộ, giỏi lên"),
        },
        overlay=OVERLAY.SUNBEAM_DIAGONAL,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_SHY,
        accent_at=L.audio.at(56),
        accent_duration=2.2,
    ),

    # s13_chart_50_2 (59..63)
    L.conv(
        _scene(
            chart(
                "Tình huống 2: Tokyo vs Địa phương",
                [
                    ("Tiền nhà Tokyo", 85, "pink"),
                    ("Tiền nhà Quê", 40, "sky"),
                    ("Giao thông Tokyo", 95, "mint"),
                    ("Giao thông Quê", 45, "sun"),
                ],
                kind="bar",
                highlight=2,
            ),
            BG.LOUNGE,
            sprite="confident.png",
        ),
        59, 63,
        overlay=OVERLAY.NEXT_STOP_HUD,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAR,
        accent_at=L.audio.at(63),
        accent_duration=2.2,
    ),

    # s14_compare_50_3 (64..70)
    L.conv(
        _scene(
            compare(
                "Phân biệt 「に比{くら}べて」 vs 「に対{たい}して」",
                "「～に比{くら}べて」",
                [
                    "So sánh mức độ hơn/kém",
                    "Đi với danh từ mốc so sánh",
                    "去年{きょねん}に比{くら}べて暖{あたた}かい",
                ],
                "「～に対{たい}して」",
                [
                    "Đối lập hai mặt / hướng tới",
                    "Không nhất thiết so hơn kém",
                    "Tránh nhầm 「によって」 (tùy theo)",
                ],
                left_tone="sky",
                right_tone="sun",
            ),
            "scenes/background/bg_japanese_ramen_shop.webp",
            sprite="pointing.png",
        ),
        64, 70,
        overlay=OVERLAY.LINE_BADGE,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(69),
        accent_duration=2.4,
    ),

    # s15_vn_51_intro (71..73)
    L.vn(
        71, 73,
        bg="scenes/background/bg_school_rooftop.webp",
        sprite="confident.png",
        board=chalkboard(
            "Mẫu 51: Quyết không 「～ものか・もんか」",
            "Vる・いA・なAな・Nな ＋ [[ものか／もんか]]",
            meaning="Quyết không ~! / Làm gì có chuyện ~!",
            note="Nhấn mạnh quyết tâm bản thân hoặc phản bác mạnh lời đối phương.",
        ),
        overlay=OVERLAY.SPEEDLINES,
        sfx=[{"kind": "anime_speed_whoosh"}],
        accent=ACCENT.BADGE_QUESTION,
        accent_at=L.audio.at(71),
        accent_duration=2.2,
    ),

    # s16_chalk_51_1 (74..79)
    L.vn(
        74, 79,
        bg=BG.LIBRARY,
        sprite="pointing.png",
        board=chalkboard(
            "Tình huống 1: Quyết tâm thi thử N2",
            "Vる・いA / なAな・Nな ＋ [[ものか／もんか]]",
            meaning="Quyết không ~ / Làm gì có chuyện ~!",
            note="Ghi nhớ chèn 「な」 sau tính từ 「な」 và danh từ.",
        ),
        danmaku={76: ("諦{あきら}める", "Từ bỏ, bỏ cuộc")},
        overlay=OVERLAY.DUST_PARTICLES,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_SPARKLE,
        accent_at=L.audio.at(76),
        accent_duration=2.4,
    ),

    # s17_kaiwa_51_2 (80..86)
    L.vn(
        80, 86,
        bg="scenes/background/bg_konbini_interior.webp",
        sprite="surprised.png",
        board=kaiwa(
            "Tình huống 2: Phản pháo 「楽{らく}なもんか！」",
            [
                (WHO["2"], "ケーキ屋{や}のバイトって箱{はこ}に詰{つ}めるだけで楽{らく}そうだよね。", "Làm thêm tiệm bánh xếp hộp chắc nhàn lắm nhỉ.", 81),
                (WHO["3"], "楽{らく}[[なもんか]]！1日{いちにち}500箱{はこ}も詰{つ}めるんだよ！", "Nhàn cái nỗi gì! Một ngày xếp tận 500 hộp đấy!", 82),
                (WHO["2"], "500箱{はこ}！？休憩{きゅうけい}する暇{ひま}もないね。", "500 hộp cơ á?! Chẳng có lúc nào nghỉ luôn nhỉ.", 83),
                (WHO["3"], "楽{らく}な仕事{しごと}[[なもんか]]、腰{こし}がパンパンなんだから。", "Làm gì có việc nào nhàn, lưng nhức mỏi đây.", 84),
                (WHO["2"], "失礼{しつれい}しました！今度{こんど}買{か}いに行{い}くよ。", "Anh xin lỗi! Lần tới anh qua ủng hộ nhé.", 85),
            ],
            reveal=True,
        ),
        danmaku={81: ("詰{つ}める", "Đóng gói, xếp vào")},
        overlay=OVERLAY.IMPACT_FLASH,
        sfx=[{"kind": "impact_flash_hit"}],
        accent=ACCENT.BADGE_ANGRY,
        accent_at=L.audio.at(82),
        accent_duration=2.4,
    ),

    # s18_vn_51_3 (87..92)
    L.vn(
        87, 92,
        bg=BG.SHOPPING,
        sprite="pointing.png",
        board=kaiwa(
            "Tình huống 3: 「もんか」 vs 「もんですか」",
            [
                (WHO["3"], "注文{ちゅうもん}を3回{さんかい}も間違{まちが}えるなんて、ひどい店{みせ}だったね。", "Nhầm đơn tận 3 lần, đúng là quán tệ thật.", 88),
                (WHO["2"], "あんな店{みせ}には二度{にど}と来{く}る[[もんか]]！", "Cái quán tệ thế này thề không bao giờ quay lại!", 89),
                (WHO["3"], "丁寧{ていねい}に言{い}いたいときは「～[[ものですか]]」になりますか？", "Muốn nói lịch sự thì đổi thành 「～ものですか」 ạ?", 90),
                (WHO["1"], "話{はな}し言葉{ことば}は「[[もんか]]」、丁寧{ていねい}形{けい}は「[[もんですか]]」です。", "Văn nói là 「もんか」, lịch sự là 「もんですか」.", 91),
            ],
            reveal=True,
        ),
        danmaku={89: ("二度{にど}と", "Không bao giờ nữa")},
        overlay=OVERLAY.LINE_BADGE,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_EXCLAIM,
        accent_at=L.audio.at(91),
        accent_duration=2.4,
    ),

    # s19_grammar_52 (93..94)
    L.conv(
        _scene(
            grammar(
                "Mẫu 52: Lẽ thường 「～というものだ」",
                parts=[
                    ("N / 普通形{ふつうけい}", "Danh từ / Thể thường", "pink"),
                    ("というものだ", "Đó mới là...", "mint"),
                ],
                join="+",
                result=("一般{いっぱん}的{てき}な本質{ほんしつ}", "Chân lý, lẽ thường"),
                note="Không phải ý kiến cá nhân mà là nhận định chung.",
                background=BG.CLASS,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        93, 94,
        overlay=OVERLAY.LUMINOUS_RIBBON,
        sfx=[{"kind": "whoosh"}],
        accent=ACCENT.STAR,
        accent_at=L.audio.at(94),
        accent_duration=2.2,
    ),

    # s20_kaiwa_52_1 (95..101)
    L.vn(
        95, 101,
        bg="scenes/background/bg_family_restaurant.webp",
        sprite="happy.png",
        board=kaiwa(
            "Tình huống 1: Giúp nhau mới là đồng đội",
            [
                (WHO["3"], "わざわざノートを貸{か}してくれてありがとう！", "Cảm ơn anh đã cất công cho em mượn vở ghi!", 96),
                (WHO["2"], "困{こま}ったときに助{たす}け合{あ}うのが仲間{なかま}[[というものだ]]よ。", "Khó khăn giúp nhau mới gọi là đồng đội chứ.", 97),
                (WHO["3"], "お礼{れい}に今日{きょう}の昼{ひる}は私{わたし}がおごります！", "Để cảm ơn, trưa nay em mời anh ăn nhé!", 98),
                (WHO["2"], "後輩{こうはい}におごらせるのは恥{は}ずかしい[[ものだ]]よ。", "Để đàn em trả tiền thì tiền bối ngại chết.", 99),
                (WHO["3"], "それじゃあ遠慮{えんりょ}なく割り勘{わりかん}にしましょう！", "Thế thì tụi mình cứ chia đôi cho thoải mái nha!", 100),
            ],
            reveal=True,
        ),
        danmaku={100: ("割り勘{わりかん}", "Chia đều tiền ăn")},
        overlay=OVERLAY.CAMERA_VIEWFINDER,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_HEART,
        accent_at=L.audio.at(97),
        accent_duration=2.4,
    ),

    # s21_vn_52_2 (102..107)
    L.vn(
        102, 107,
        bg=BG.DESK,
        sprite="smile.png",
        board=kaiwa(
            "Tình huống 2: Kỳ vọng quá đà rồi!",
            [
                (WHO["3"], "あと1週間{しゅうかん}だけど、エヌツー満点{まんてん}を目指{めざ}そうかな！", "Còn 1 tuần nữa, em đặt mục tiêu N2 điểm tối đa nha!", 103),
                (WHO["2"], "勉強{べんきょう}せずに満点{まんてん}なんて、期待{きたい}しすぎ[[というものだ]]よ。", "Chưa học mà đòi điểm tuyệt đối, kỳ vọng quá đà rồi.", 104),
                (WHO["3"], "うっ…正論{せいろん}すぎて言{い}い返{かえ}せないです。", "Ực... nói chí lý quá làm em chẳng cãi lại được.", 105),
                (WHO["2"], "過去問{かこもん}から地道{じみち}にいこう。それが近道{ちかみち}[[というもの]]さ。", "Cứ cày đề cũ từ từ đi. Đó mới là đường tắt đấy.", 106),
            ],
            reveal=True,
        ),
        danmaku={105: ("正論{せいろん}", "Lẽ phải, lời chí lý")},
        overlay=OVERLAY.WHITE_FLASH,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.BADGE_SWEAT,
        accent_at=L.audio.at(105),
        accent_duration=2.2,
    ),

    # s22_compare_52_3 (108..113)
    L.conv(
        _scene(
            compare(
                "Phân biệt 「というものだ」 vs 「と思{おも}う」",
                "「～というものだ」",
                [
                    "Nhận định chung, lẽ thường",
                    "Không mang tính ý kiến riêng",
                    "Hợp câu chiêm nghiệm, châm ngôn",
                ],
                "「～と思{おも}う」",
                [
                    "Cảm nghĩ, ý kiến cá nhân",
                    "Có thể khác với số đông",
                    "Dùng tự do trong hội thoại",
                ],
                left_tone="sky",
                right_tone="sun",
            ),
            BG.RIVERSIDE if hasattr(BG, "RIVERSIDE") else "scenes/background/bg_riverside_sunset.webp",
            sprite="confident.png",
        ),
        108, 113,
        overlay=OVERLAY.LUMINOUS_RIBBON,
        sfx=[{"kind": "ethereal_swell"}],
        accent=ACCENT.BADGE_AHA,
        accent_at=L.audio.at(112),
        accent_duration=2.4,
    ),

    # s23_vn_lead_dialogue (114..114)
    L.vn(
        114, 114,
        bg=BG.CLASS,
        sprite="happy.png",
        bubbles={
            114: ("総{そう}まとめ会話{かいわ}", "Hội thoại tổng hợp: Trước kỳ thi N2"),
        },
        overlay=OVERLAY.LINE_BADGE,
        sfx=[{"kind": "whoosh"}],
    ),

    # s24_dialogue_summary (115..122) — tuyệt đối không hiện cô Izumi
    L.conv(
        _highlight_dialogue(
            L.dialogue(
                115, 122,
                background="scenes/background/school_library_background_illust__32b81220.webp",
                title="Hội thoại: Ôn tập trước kỳ thi",
                hide_sprite=True,
            ),
            ["ばかりに", "ことはない", "に比{くら}べて", "もんか", "というものだ"],
        ),
        115, 122,
        overlay=OVERLAY.CINEMA_LETTERBOX,
        sfx=[{"kind": "pop"}],
        hide_sprite=True,
    ),

    # s25_vn_lead_practice (123..123)
    L.vn(
        123, 123,
        bg=BG.SEMINAR,
        sprite="confident.png",
        bubbles={
            123: ("実力{じつりょく}チェック！", "Kiểm tra nhanh trình độ N2"),
        },
        overlay=OVERLAY.NEXT_STOP_HUD,
        sfx=[{"kind": "whoosh"}],
    ),

    # s26_practice_quiz (124..129) — 3 câu trắc nghiệm chuẩn N2
    L.conv(
        _scene(
            L.practice(
                124, 125,
                question="急{いそ}いで家{いえ}を出{で}た（　）、スマホを忘{わす}れてしまった。",
                options=["おかげで", "ばかりに", "ことに", "ものの"],
                answer=1,
                explain="Dẫn ra kết quả đáng tiếc (quên điện thoại): dùng 「ばかりに」.",
                delay=round(L.audio.utterance(124).duration_s, 1),
                title="Trắc nghiệm 1/3: JLPT N2",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        124, 125,
        sfx=[{"kind": "ting"}],
    ),
    L.conv(
        _scene(
            L.practice(
                126, 127,
                question="この町{まち}は5年前{ごねんまえ}（　）、緑{みどり}がとても増{ふ}えましたね。",
                options=["に比{くら}べて", "に対{たい}して", "について", "にとって"],
                answer=0,
                explain="So sánh sự thay đổi của thị trấn với mốc 5 năm trước: dùng 「に比{くら}べて」.",
                delay=round(L.audio.utterance(126).duration_s, 1),
                title="Trắc nghiệm 2/3: JLPT N2",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        126, 127,
        sfx=[{"kind": "ting"}],
    ),
    L.conv(
        _scene(
            L.practice(
                128, 129,
                question="そんな小{ちい}さなミス、気{き}に（　）よ。次{つぎ}がんばろう！",
                options=["するばかりだ", "するものか", "することはない", "というものだ"],
                answer=2,
                explain="Khuyên nhủ động viên \"không cần phải bận tâm\": dùng 「することはない」.",
                delay=round(L.audio.utterance(128).duration_s, 1),
                title="Trắc nghiệm 3/3: JLPT N2",
                think=5,
            ),
            BG.CLASS,
            sprite="pointing.png",
        ),
        128, 129,
        sfx=[{"kind": "ting"}],
    ),

    # s27_cards_register (130..133)
    L.vn(
        130, 133,
        bg=BG.LOUNGE,
        sprite="pointing.png",
        board=cards(
            "Lưu ý văn phong N2 (48〜52)",
            [
                ("「～もんか」", "Chỉ dùng với bạn thân", "🚫", 132),
                ("「～ことはない」", "Tránh dùng với người trên", "⚠️", 132),
                ("「～ばかりに」", "Chỉ dùng cho kết quả xấu", "📌", 133),
            ],
        ),
        overlay=OVERLAY.WASHI_PAPER,
        sfx=[{"kind": "pop"}],
        accent=ACCENT.STAMP_NG,
        accent_at=L.audio.at(131),
        accent_duration=2.4,
    ),

    # s28_vn_challenge_outro (134..140)
    L.vn(
        134, 140,
        bg=BG.CAFE_BG,
        sprite="clap.png",
        bubbles={
            134: ("会話{かいわ}チャレンジ！", "Thử thách đặt câu của riêng bạn!"),
            135: ("問{とい}1：「～ばかりに」", "Kể 1 lỗi nhỏ gần đây trong 5 giây!"),
            137: ("問{とい}2：「～に比{くら}べて」", "So sánh năm ngoái và năm nay trong 5 giây!"),
            139: ("48〜52 クリア！", "Nhớ ôn nối tiếp phần 53〜59 nhé!"),
        },
        overlay=OVERLAY.SPARKLE_DUST,
        sfx=[{"kind": "ting"}],
        accent=ACCENT.CONFETTI_BURST,
        accent_at=L.audio.at(139),
        accent_duration=2.6,
    ),
]

L.save(scenes, check=True, strict=True)

short(
    L,
    start=(2, 2),
    grammar={
        "cue": 6,
        "title": "Mẫu 48: 「～ばかりに」",
        "parts": [
            ("普通形{ふつうけい}", "Thể thường", "pink"),
            ("なAな／Nな", "Danh/Tính na", "sky"),
            ("ばかりに", "Chỉ vì...", "sun"),
        ],
        "join": "+",
        "result": ("悪{わる}い結果{けっか}", "Hối tiếc đáng tiếc"),
        "note": "Cấm dùng kết quả tốt: 「合格{ごうかく}したばかりに」 ❌",
    },
    examples=[
        ("ゼロを1つ多{おお}く打{う}った[[ばかりに]]…", "Chỉ tại gõ dư một số 0 mà...", 6),
        ("❌ 合格{ごうかく}したばかりに ／ ⭕ おかげで", "Không dùng cho kết quả tốt", 7),
    ],
    bg=BG.CLASS,
    sprite="pointing.png",
    examples_title="Ví dụ cốt lõi: 「～ばかりに」",
)
