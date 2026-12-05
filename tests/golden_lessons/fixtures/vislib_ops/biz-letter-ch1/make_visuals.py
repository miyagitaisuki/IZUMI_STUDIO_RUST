import sys; sys.path.insert(0, "..")
from _vislib import *

L = Lesson(__file__)
vn, practice, conv = L.vn, L.practice, L.conv
OFFICE, CLASS = BG.OFFICE, BG.CLASS

scenes = []
scenes.append(vn(0, 6, BG.LOBBY, "explaining.png", danmaku={2: ("正式{せいしき}", "chính thức")}))
scenes.append(conv({"template": "compare",
               "title": "文書の種類：社内と社外",
               "left": {"title": "社内文書{しゃないぶんしょ}（上司{じょうし}へ）", "items": ["稟議書{りんぎしょ}", "企画書{きかくしょ}", "報告書{ほうこくしょ}"], "tone": "sky"},
               "right": {"title": "社外文書{しゃがいぶんしょ}（取引先{とりひきさき}へ）", "items": ["依頼状{いらいじょう}", "請求状{せいきゅうじょう}", "督促状{とくそくじょう}"], "tone": "sun"}}, 7, 11))
scenes.append(vn(12, 15, CLASS, "pointing.png", board=cards("よく使う社外文書", [
    ("依頼状{いらいじょう}", "thư nhờ vả", "📨", 13),
    ("照会状{しょうかいじょう}", "thư hỏi thông tin", "🔍", 13),
    ("請求状{せいきゅうじょう}", "thư đòi thanh toán", "💴", 13),
    ("督促状{とくそくじょう}", "thư nhắc nợ", "⚠️", 14)])))
scenes.append(vn(16, 19, CLASS, "explaining.png", board=cards("よく使う社内文書", [
    ("稟議書{りんぎしょ}", "tờ trình xin duyệt", "📋", 16),
    ("企画書{きかくしょ}", "đề án", "💡", 16),
    ("報告書{ほうこくしょ}", "báo cáo", "📝", 16)])))
scenes.append(vn(20, 21, CLASS, "explaining.png", ink=chalk(("write", "ゲーム：社内？社外？", 0.4), ("write", "： 相手は会社の中？外？", 2.2))))
scenes.append(practice(22, 23, "「お礼状{おれいじょう}」は、社内？社外？", ["社内", "社外"], 1,
                       "お礼状は取引先に送る手紙なので社外文書です。"))
scenes.append(practice(24, 25, "「議事録{ぎじろく}」は、社内？社外？", ["社内", "社外"], 0,
                       "議事録は会議の内容を社員が共有するための文書なので社内文書です。"))
scenes.append(vn(26, 27, BG.DESK, "proud.png"))
scenes.append(conv({"template": "grammar", "title": "ビジネス文書の三つの役割",
               "parts": [{"text": "情報{じょうほう}を伝{つた}える", "label": "truyền thông tin", "tone": "sky"},
                         {"text": "考{かんが}えを整理{せいり}する", "label": "sắp xếp suy nghĩ", "tone": "mint"},
                         {"text": "礼儀{れいぎ}を表{あらわ}す", "label": "thể hiện lễ nghi", "tone": "sun"}],
               "join": "+", "result": {"text": "文書{ぶんしょ}", "label": "văn bản thương mại"}}, 28, 36))
scenes.append(conv({"template": "email", "title": "はなちゃんのメール（悪い例）",
               "windowTitle": "新規メール", "to": "yamamoto@example.jp", "subject": "会議",
               "body": [{"tag": "A", "text": "山本様", "tone": "sky"},
                        {"tag": "B", "text": "明日よろしく。", "tone": "pink"}],
               "focus": "subject",
               "badges": {"subject": "① 件名がない"},
               "callout": {"badge": "❌", "bad": "明日よろしく", "note": "② いつ・どこ・何時かが分からない", "tone": "pink"}}, 37, 41))
scenes.append(conv({"template": "email", "title": "直したメール（良い例）",
               "windowTitle": "新規メール", "to": "yamamoto@example.jp", "subject": "三月会議のご案内",
               "body": [{"tag": "A", "text": "山本様", "tone": "sky"},
                        {"tag": "B", "text": "三月十日、午後三時、本社第三会議室で会議を行います。", "tone": "mint"},
                        {"tag": "C", "text": "議題：販促イベントについて", "tone": "sun"}],
               "focus": "body",
               "callout": {"badge": "⭕", "good": "日時・場所・議題をはっきり", "tone": "mint"}}, 42, 46))
scenes.append(vn(47, 55, BG.MEETING, "worried.png", danmaku={50: ("信用{しんよう}", "uy tín"), 52: ("誤字{ごじ}", "lỗi chính tả")}))
scenes.append(conv({"template": "compare", "title": "新人がよくする間違い",
               "left": {"title": "よくある間違い", "items": ["❌「かもしれません」を多用", "❌ 敬語の使い過ぎ", "❌「です・ます」と「だ・である」を混ぜる"], "tone": "sun"},
               "right": {"title": "正しい書き方", "items": ["✅ はっきり書く", "✅ 敬語は適度に", "✅ 文体を一つに統一"], "tone": "mint"}}, 56, 61))
scenes.append(vn(62, 63, BG.SEMINAR, "explaining.png"))
scenes.append(practice(64, 65, "ビジネス文書の三つの役割は、どれでしょうか？",
                       ["情報を伝える・考えを整理する・礼儀を表す", "メールだけを送る", "ゲームをする"], 0,
                       "情報を伝える、考えを整理する、礼儀を表す、の三つです。"))
scenes.append(practice(66, 67, "社外文書は、どちらでしょうか？", ["社内文書", "社外文書"], 1,
                       "取引先に送る文書は社外文書です。"))
scenes.append(practice(68, 70, "会議の案内で、一番大事な情報は何でしょうか？",
                       ["日時・場所・議題", "好きな色", "天気"], 0,
                       "日時、場所、議題をはっきり書くことが大事です。"))
scenes.append(practice(71, 73, "「です・ます」と「だ・である」は、どうしますか？",
                       ["途中で混ぜない", "混ぜてもいい"], 0,
                       "一つの文書の中で文体を統一します。"))
scenes.append(practice(74, 76, "文書で一番気をつけたいことは、何でしょうか？",
                       ["正確に、礼儀正しく", "とにかく早く"], 0,
                       "正確さと礼儀が大切です。誤字も許されません。"))
scenes.append(vn(77, 81, BG.OFFICE2, "wink.png"))

L.save(scenes)
