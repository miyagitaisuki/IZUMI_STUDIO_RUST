import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

# Chương 4 ② 文例（連絡・お礼・お知らせ）— mọi ví dụ (công ty, người, sản phẩm, số liệu) do kênh tự soạn.
L = Lesson(__file__, outfit="izumi_teacher", warn_script=True)

SUB = "ビジネス日本語 ・ 第4章 ② メールの文例"
L.intro(
    title="ビジネスメール ② 文例",
    subtitle=SUB,
    text="「都合{つごう}を教{おし}えて」だけのメール…返事{へんじ}が来{こ}ない！今日{きょう}は連絡{れんらく}・お礼{れい}・お知{し}らせのメールを書{か}きます！",
    translation="Email chỉ ghi “Cho biết lịch rảnh”… chẳng ai trả lời! Hôm nay viết email liên lạc, cảm ơn và thông báo!",
    sprite="worried.png",
    video_bg="video/hooks/16x9/hook_tokyo_morning_commute.mp4",
    save=True,
)
L.outro(
    title="次回{じかい}はお詫{わ}びメール！",
    subtitle=SUB,
    text="最後{さいご}まで見{み}てくれてありがとうございました！次{つぎ}はお詫{わ}びのメールです。チャンネル登録{とうろく}もよろしくお願{ねが}いします。",
    translation="Cảm ơn các bạn đã xem đến cuối! Lần sau là email xin lỗi. Nhớ đăng ký kênh giúp cô nhé!",
    sprite="bow.png",
    video_bg="scenes/outro/starry_night_through_window_71661e7e.mp4",
    save=True,
)

scenes = [
    # s01_hook_no_deadline (cue 0..4)
    L.vn(0, 4, bg=BG.OFFICE, sprite="worried.png",
         danmaku={2: ("締{し}め切{き}り", "hạn chót"), 4: ("文例{ぶんれい}", "mẫu văn")}),

    # s02_common_rules_cards (cue 5..9)
    L.vn(5, 9, bg=BG.SEMINAR, sprite="explaining.png",
         board=cards(
             "メールの共通{きょうつう}ルール",
             [
                 ("件名{けんめい}で内容{ないよう}が分{わ}かる", "tiêu đề nói rõ nội dung", "📨", 6),
                 ("本文{ほんぶん}は短{みじか}く", "nội dung ngắn gọn", "✂️", 7),
                 ("日時{にちじ}・数字{すうじ}ははっきり", "ngày giờ, số liệu rõ ràng", "🔢", 7),
                 ("返事{へんじ}がほしい時{とき}は締{し}め切{き}り", "cần trả lời: ghi hạn chót", "⏰", 8),
             ],
         )),

    # s03_title_case1 (cue 10)
    L.conv(
        title_card("文例{ぶんれい}1　連絡{れんらく}・確認{かくにん}", subtitle="打{う}ち合{あ}わせの日程{にってい}を決{き}めるメール"),
        10, 10,
    ),

    # s04_case1_schedule_email — tự soạn (cue 11..20, tự tách 2 cảnh để chữ >= 34 px)
    L.conv(
        email(
            "文例{ぶんれい}1　連絡{れんらく}・確認{かくにん}",
            to="kankeisha@aoba-foods.example.jp",
            subject="秋{あき}の新商品{しんしょうひん}説明会{せつめいかい}　準備会議{じゅんびかいぎ}の日程{にってい}について",
            body=[
                ("A", "関係者{かんけいしゃ}各位{かくい}", "sky", 13),
                ("B", "いつもお世話{せわ}になっております。", "mint", 13),
                ("C", "準備会議{じゅんびかいぎ}を来週中{らいしゅうちゅう}に一時間{いちじかん}ほど開{ひら}きたいと考{かんが}えております。", "sun", 14),
                ("D", "ご都合{つごう}の悪{わる}い時間帯{じかんたい}をお知{し}らせいただけますでしょうか。", "sun", 15),
                ("E", "お忙{いそが}しいところ恐{おそ}れ入{い}りますが、水曜日{すいようび}17時{じ}までにご返信{へんしん}ください。", "pink", 17),
                ("F", "取{と}り急{いそ}ぎ用件{ようけん}のみにて失礼{しつれい}いたします。", "mint", 19),
            ],
            window_title="新規{しんき}メール — あおば食品{しょくひん} 森田{もりた}",
            signature=["あおば食品株式会社{しょくひんかぶしきがいしゃ}　営業企画部{えいぎょうきかくぶ}　森田{もりた}"],
            badges={"subject": "① 件名", "body": "② 本文", "signature": "③ 署名"},
        ),
        11, 20,
    ),

    # s05_variation_chalk (cue 21..23)
    L.vn(21, 23, bg=BG.CLASS, sprite="wink.png",
         ink=chalk(
             ("write", "日程変更のお願い", 0.4),
             ("write", "理由とお詫び", 2.2),
             ("write", "恐縮ですが", 4.0),
         )),

    # s06_title_case2 (cue 24)
    L.conv(
        title_card("文例{ぶんれい}2　お礼{れい}のメール", subtitle="試作品{しさくひん}を送{おく}ってもらったとき"),
        24, 24,
    ),

    # s07_case2_sample_image — ảnh minh họa sinh qua IMEJI v2 local SD (cue 25)
    L.conv(
        image_scene(
            "試作品{しさくひん}ノートが届{とど}いた",
            [("imeji-images/img_1a24a9b8ad56ddef076.png", "試作品{しさくひん}二冊{にさつ}が到着{とうちゃく}")],
        ),
        25, 25,
    ),

    # s08_case2_thanks_email — tự soạn (cue 26..32, tự tách 2 cảnh để chữ >= 34 px)
    L.conv(
        email(
            "文例{ぶんれい}2　お礼{れい}",
            to="kawaguchi@midori-bungu.example.jp",
            subject="ノート試作品{しさくひん}ご送付{そうふ}の御礼{おんれい}",
            body=[
                ("A", "みどり文具株式会社{ぶんぐかぶしきがいしゃ}　営業部{えいぎょうぶ}　川口様{かわぐちさま}", "sky", 26),
                ("B", "いつもお世話{せわ}になっております。さくら商会{しょうかい}の中村{なかむら}です。", "mint", 26),
                ("C", "ご依頼{いらい}いたしました試作品{しさくひん}二冊{にさつ}、本日{ほんじつ}確{たし}かに受{う}け取{と}りました。", "sun", 27),
                ("D", "お忙{いそが}しいところ早々{そうそう}にお送{おく}りいただき、ありがとうございました。", "pink", 29),
                ("E", "今後{こんご}、試作品{しさくひん}をもとに社内{しゃない}で検討{けんとう}してまいります。", "sky", 31),
                ("F", "以上{いじょう}、取{と}り急{いそ}ぎお礼{れい}まで。", "mint", 32),
            ],
            window_title="新規{しんき}メール — さくら商会{しょうかい} 中村{なかむら}",
            signature=["さくら商会株式会社{しょうかいかぶしきがいしゃ}　購買部{こうばいぶ}　中村{なかむら}"],
            badges={"subject": "① 件名", "body": "② 本文"},
        ),
        26, 32,
    ),

    # s09_title_case3 (cue 33)
    L.conv(
        title_card("文例{ぶんれい}3　お知{し}らせのメール", subtitle="新{あたら}しい商品{しょうひん}・講座{こうざ}の案内{あんない}"),
        33, 33,
    ),

    # s10_case3_intro_broll_vn — B-roll chuyển cảnh (cue 34)
    L.vn(34, 34, bg=BG.CAFE, sprite="explaining.png",
         danmaku={34: ("開講{かいこう}", "khai giảng")}),

    # s11_case3_notice_email — tự soạn (cue 35..37)
    L.conv(
        email(
            "文例{ぶんれい}3　お知{し}らせ",
            to="kyomu@nihongo-school.example.jp",
            subject="オンライン講座{こうざ}「はじめてのビジネスメール」開講{かいこう}のお知{し}らせ",
            body=[
                ("A", "日本語学校{にほんごがっこう}　ご担当者様{たんとうしゃさま}", "sky", 35),
                ("B", "平素{へいそ}よりご愛顧{あいこ}いただきありがとうございます。", "mint", 36),
                ("C", "このたび弊社{へいしゃ}では、オンライン講座{こうざ}を開講{かいこう}いたしました。", "sun", 37),
                ("D", "詳{くわ}しくは弊社{へいしゃ}ウェブサイトをぜひご覧{らん}ください。", "sky", 37),
                ("E", "ご質問{しつもん}は、弊社{へいしゃ}広報部{こうほうぶ}までお気軽{きがる}にお尋{たず}ねください。", "pink", 37),
            ],
            window_title="新規{しんき}メール — ひかり出版{しゅっぱん} 広報部{こうほうぶ}",
            signature=["ひかり出版{しゅっぱん}　広報部{こうほうぶ}　TEL: 03-XXXX-XXXX"],
            badges={"subject": "① 件名", "body": "② 本文", "signature": "③ 連絡先"},
        ),
        35, 37,
    ),

    # s12_notice_tips_cards (cue 38..41)
    L.vn(38, 41, bg=BG.LOUNGE, sprite="pointing.png",
         board=cards(
             "お知{し}らせのコツ",
             [
                 ("押{お}しが強{つよ}すぎない", "đừng ép quá", "🙅", 39),
                 ("詳{くわ}しくはウェブサイトへ", "chi tiết: dẫn sang web", "🌐", 40),
                 ("問{と}い合{あ}わせ先{さき}を必{かなら}ず書{か}く", "luôn ghi nơi liên hệ", "☎️", 41),
             ],
         )),

    # s13_plain_vs_mail_compare (cue 42..44)
    L.conv(
        compare(
            "普通{ふつう}の言{い}い方{かた}とメール",
            "普通{ふつう}",
            ["都合{つごう}を教{おし}えて", "もらいました", "見{み}てね"],
            "メール",
            ["ご都合{つごう}をお知{し}らせいただけますでしょうか", "確{たし}かに受{う}け取{と}りました", "ぜひご覧{らん}ください"],
            left_tone="pink",
            right_tone="mint",
        ),
        42, 44,
    ),

    # s14_quiz_deadline_practice (cue 45..46)
    L.practice(
        45, 46,
        question="返事がほしいメールに、必ず書くのは？",
        options=["自分の趣味", "締め切り（曜日と時間）", "長いあいさつ"],
        answer=1,
        explain="返事がほしいときは、締め切りを曜日と時間まで書きます。",
        think=5,
    ),

    # s15_quiz_thanks_drills (cue 47..48)
    L.vn(47, 48, bg=BG.CLASS, sprite="pointing.png",
         board=drills(
             "クイズ：メールのお礼{れい}",
             [
                 ("サンプル、もらいました", "本日{ほんじつ}確{たし}かに受{う}け取{と}りました", 48),
             ],
             mode="quiz",
         )),

    # s16_summary_cards (cue 49..50)
    L.vn(49, 50, bg=BG.OFFICE2, sprite="explaining.png",
         board=cards(
             "今日{きょう}のまとめ",
             [
                 ("件名{けんめい}で内容{ないよう}が分{わ}かる", "tiêu đề rõ nội dung", "📨", 49),
                 ("連絡{れんらく}は締{し}め切{き}り", "liên lạc: có hạn chót", "⏰", 50),
                 ("お礼{れい}は素早{すばや}く", "cảm ơn: thật nhanh", "🙏", 50),
                 ("お知{し}らせは問{と}い合{あ}わせ先{さき}", "thông báo: nơi liên hệ", "☎️", 50),
             ],
         )),

    # s17_next_broll_vn — B-roll ga tàu kết bài (cue 51..52)
    L.vn(51, 52, bg=BG.STATION, sprite="clap.png",
         danmaku={52: ("お詫{わ}び", "lời xin lỗi")}),
]

L.save(scenes, check=True, strict=True)

short(
    L,
    start=(10, 11),
    grammar={
        "cue": 15,
        "title": "日程{にってい}メールのNGとOK",
        "parts": [
            ("都合{つごう}を教{おし}えて", "NG", "pink"),
            ("締{し}め切{き}りを書{か}く", "OK", "mint"),
        ],
        "join": "→",
        "result": ("水曜{すいよう}17時{じ}までにご返信{へんしん}", "締{し}め切{き}り"),
    },
    examples=[
        ("水曜日{すいようび}17時{じ}までにご返信{へんしん}ください", "Trả lời trước 17h thứ Tư", 17),
        ("取{と}り急{いそ}ぎ用件{ようけん}のみにて失礼{しつれい}いたします", "Xin phép chỉ nói việc chính", 19),
    ],
    bg=BG.OFFICE,
    sprite="pointing.png",
    examples_title="日程{にってい}メールの定番{ていばん}フレーズ",
)
