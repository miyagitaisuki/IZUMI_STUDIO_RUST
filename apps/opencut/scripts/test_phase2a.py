"""Verification tests for Phase 2A:
1. Semantic Document Parser (`scripts/ingest_source.py`):
   - Word `.docx`: `<w:ruby>`, red `<w:u>`, red RGB text, Unicode circles, VML `<v:oval>` & DrawingML `<wps:wsp>`, tables
   - PDF `.pdf` (PyMuPDF): `get_text("dict")` + `get_drawings()` underline & off-center red oval (+12px horizontal padding)
   - Raster PNG HSV Red Mask fallback (`detect_red_circles_in_image`)
   - Auto-Chapter Splitter (`split_exam_chapters` + top-3 `short_candidates`)
2. SudachiPy morphological disambiguation (`scripts/homographs.py` + `scripts/pron_review.py` triage)
3. Project Profiles (`project.yaml` via `python -m scripts.vislib init --profile ... --level ... --style ...`)
"""
from __future__ import annotations

from pathlib import Path
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))
if str(REPO / "scripts") not in sys.path:
    sys.path.insert(0, str(REPO / "scripts"))

try:
    from docx import Document  # noqa: E402
    from docx.shared import RGBColor  # noqa: E402
    from lxml import etree  # noqa: E402
    _HAS_DOCX = True
except ImportError:
    _HAS_DOCX = False

try:
    import pymupdf  # noqa: E402
    _HAS_PYMUPDF = True
except ImportError:
    _HAS_PYMUPDF = False

from PIL import Image, ImageDraw  # noqa: E402

import homographs  # noqa: E402
import ingest_source  # noqa: E402
import pron_review  # noqa: E402
from scripts.vislib import Lesson, load_project_yaml  # noqa: E402
from scripts.vislib.__main__ import main as vislib_cli  # noqa: E402


class TestPhase2A(unittest.TestCase):
    @unittest.skipUnless(_HAS_DOCX, "python-docx not installed")
    def test_docx_ruby_underline_red_circle_shapes_and_table(self):
        with tempfile.TemporaryDirectory() as tmp:
            docx_path = Path(tmp) / "keigo_sample.docx"
            doc = Document()
            doc.add_heading("ビジネス敬語テスト", level=1)

            # Paragraph with real OpenXML `<w:ruby>` (`拝見{はいけん}`)
            p_ruby = doc.add_paragraph()
            ruby_xml = (
                '<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
                "  <w:ruby>"
                "    <w:rt><w:r><w:t>はいけん</w:t></w:r></w:rt>"
                "    <w:rubyBase><w:r><w:t>拝見</w:t></w:r></w:rubyBase>"
                "  </w:ruby>"
                "</w:r>"
            )
            p_ruby._p.append(etree.fromstring(ruby_xml))
            p_ruby.add_run("いたします。")

            # Paragraph with red underline (`<w:u w:val="single" w:color="FF0000"/>`) and Unicode circle `①`
            p_ann = doc.add_paragraph()
            r_bad = p_ann.add_run("見てください")
            r_bad.underline = True
            u_el = etree.ElementBase.xpath(r_bad._r, "./w:rPr/w:u", namespaces=ingest_source.DOCX_NS)[0]
            u_el.set(f"{{{ingest_source.DOCX_NS['w']}}}color", "FF0000")
            r_sep = p_ann.add_run(" → ")
            r_ok = p_ann.add_run("① ご査収ください")
            r_ok.font.color.rgb = RGBColor(0xD0, 0x10, 0x10)

            # Paragraph with a floating VML `<v:oval strokecolor="#ff0000"/>` and DrawingML `<wps:wsp>`
            p_shape = doc.add_paragraph("正解はBです")
            vml_xml = (
                '<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
                'xmlns:v="urn:schemas-microsoft-com:vml">'
                '  <w:pict><v:oval strokecolor="#ff0000"/></w:pict>'
                "</w:r>"
            )
            p_shape._p.append(etree.fromstring(vml_xml))

            p_wps = doc.add_paragraph("選択肢C")
            wps_xml = (
                '<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
                'xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" '
                'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">'
                "  <w:drawing><wps:wsp>"
                '    <wps:spPr><a:prstGeom prst="ellipse"/><a:ln><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln></wps:spPr>'
                "  </wps:wsp></w:drawing>"
                "</w:r>"
            )
            p_wps._p.append(etree.fromstring(wps_xml))

            # Table with underlined cell
            tbl = doc.add_table(rows=2, cols=2)
            tbl.cell(0, 0).text = "NG"
            tbl.cell(0, 1).text = "OK"
            c_ng = tbl.cell(1, 0).paragraphs[0].add_run("行く")
            c_ng.underline = True
            tbl.cell(1, 1).text = "伺う"

            doc.save(str(docx_path))

            ir = ingest_source.ingest_file(docx_path)
            self.assertEqual(ir["source_kind"], "docx")
            self.assertEqual(ir["title"], "ビジネス敬語テスト")
            self.assertEqual(ir["ruby_dictionary"].get("拝見"), "はいけん")
            self.assertTrue(any("拝見{はいけん}" in b["text"] for b in ir["blocks"]))

            all_annots = [a for b in ir["blocks"] for a in b.get("annotations", [])]
            underlines = [a for a in all_annots if a["tag"] == "focus_underline"]
            red_circles = [a for a in all_annots if a["tag"] == "red_circled"]
            self.assertTrue(any(a["text"] == "見てください" and a["is_red"] for a in underlines))
            self.assertTrue(any(a["source"] == "unicode_circle" for a in red_circles))
            self.assertTrue(any(a["source"] == "xml_shape_oval" and a.get("geom") == "v:oval" for a in red_circles))
            self.assertTrue(any(a["source"] == "xml_shape_oval" and a.get("geom") == "ellipse" for a in red_circles))

            tables = [b for b in ir["blocks"] if b["kind"] == "table"]
            self.assertEqual(len(tables), 1)
            self.assertEqual(tables[0]["rows"][0], ["NG", "OK"])
            self.assertTrue(any(a["tag"] == "focus_underline" for a in tables[0]["annotations"]))

    @unittest.skipUnless(_HAS_PYMUPDF, "pymupdf not installed")
    def test_pdf_drawings_underline_and_offcenter_red_oval(self):
        with tempfile.TemporaryDirectory() as tmp:
            pdf_path = Path(tmp) / "exam_sample.pdf"
            doc = pymupdf.open()
            page = doc.new_page(width=595, height=842)
            # Heading
            page.insert_text((50, 70), "JLPT N4 Practice", fontsize=18, color=(0, 0, 0))
            # Text with a red underline stroke directly beneath it
            page.insert_text((60, 140), "underlined_phrase", fontsize=12, color=(0, 0, 0))
            page.draw_line((58, 143), (175, 143), color=(0.95, 0.05, 0.05), width=1.5)
            # Answer choice with a red oval drawn slightly off-center (+8px right)
            page.insert_text((60, 210), "B. correct", fontsize=12, color=(0, 0, 0))
            page.draw_oval(pymupdf.Rect(68, 195, 130, 218), color=(0.9, 0.05, 0.05), width=1.5)
            doc.save(str(pdf_path))
            doc.close()

            ir = ingest_source.ingest_file(pdf_path)
            self.assertEqual(ir["source_kind"], "pdf")
            all_annots = [a for b in ir["blocks"] for a in b.get("annotations", [])]
            self.assertTrue(any(a["tag"] == "focus_underline" and "underlined_phrase" in a["text"] and a["is_red"] for a in all_annots))
            self.assertTrue(any(a["tag"] == "red_circled" and "B. correct" in a["text"] and a["source"] == "pdf_drawing_oval" for a in all_annots))
            self.assertTrue(all(b["provenance"]["page"] == 1 for b in ir["blocks"]))

    def test_hsv_red_mask_on_rasterized_png(self):
        with tempfile.TemporaryDirectory() as tmp:
            img_path = Path(tmp) / "page.png"
            im = Image.new("RGB", (400, 200), (255, 255, 255))
            draw = ImageDraw.Draw(im)
            # Off-center red oval around x=110..190, y=60..100
            draw.ellipse((110, 60, 190, 100), outline=(230, 20, 20), width=4)
            im.save(img_path)

            words = [
                {"text": "target_word", "bbox": [100, 65, 175, 95]},  # touches via +12px horizontal padding
                {"text": "far_word", "bbox": [280, 65, 360, 95]},
            ]
            hits = ingest_source.detect_red_circles_in_image(img_path, words, pad_x=12)
            self.assertEqual([h["text"] for h in hits], ["target_word"])
            self.assertEqual(hits[0]["source"], "hsv_red_mask")

    @unittest.skipUnless(_HAS_DOCX, "python-docx not installed")
    def test_auto_chapter_splitter_and_short_candidates(self):
        with tempfile.TemporaryDirectory() as tmp:
            docx_path = Path(tmp) / "drill_12.docx"
            doc = Document()
            doc.add_heading("JLPT N4 模擬試験", level=1)
            for q in range(1, 13):
                p = doc.add_paragraph(f"問{q}. これはテスト問題{q}です。")
                if q in (2, 7, 11):
                    # Give Q2, Q7, Q11 extra annotations so they rank top-3 for Shorts
                    r1 = p.add_run(" 重要ポイント")
                    r1.underline = True
                    r2 = p.add_run(" ① 正解")
                    r2.font.color.rgb = RGBColor(0xE0, 0x10, 0x10)
            doc.save(str(docx_path))

            ir = ingest_source.ingest_file(docx_path)
            self.assertEqual(ir["summary"]["question_count"], 12)
            top_nums = {c["question_number"] for c in ir["short_candidates"]}
            self.assertEqual(top_nums, {2, 7, 11})

            parts = ingest_source.split_exam_chapters(ir, per_part=5, top_shorts=3)
            self.assertEqual(len(parts), 3)
            self.assertEqual([p["summary"]["question_count"] for p in parts], [5, 5, 2])

    def test_sudachi_disambiguation_and_pron_review_triage(self):
        # 1. Clean common Japanese -> SudachiPy resolves with high confidence
        res_clean = homographs.analyze_with_sudachi("資料を確認します")
        self.assertEqual(res_clean["engine"], "sudachi_c")
        self.assertEqual(res_clean["needs_human_review"], [])
        self.assertIn("資料{しりょう}", res_clean["annotated"])
        self.assertIn("確認{かくにん}", res_clean["annotated"])

        # 2. Word `<w:ruby>` dictionary overrides homograph ambiguity -> PASS
        res_ruby = homographs.analyze_with_sudachi("市場を見ます", ruby_dict={"市場": "しじょう"})
        self.assertEqual(res_ruby["needs_human_review"], [])
        self.assertIn("市場{しじょう}", res_ruby["annotated"])

        # 3. Proper nouns + high-ambiguity homographs without `<w:ruby>` -> NEEDS_HUMAN_REVIEW in pron_review
        triage = pron_review.triage_homographs([
            "山田太郎さんは東京へ出張します。",
            "市場で辛い料理を食べました。",
            "何で来ましたか。",
        ])
        self.assertEqual(triage["status"], "NEEDS_HUMAN_REVIEW")
        self.assertEqual(triage["engine"], "sudachi_c")
        reasons = {it["reason"] for it in triage["needs_human_review"]}
        surfaces = {it["surface"] for it in triage["needs_human_review"]}
        self.assertIn("proper_noun", reasons)
        self.assertIn("context_homograph", reasons)
        self.assertTrue("市場" in surfaces or "辛い" in surfaces)

    def test_project_profiles_cli_and_lesson_loader(self):
        with tempfile.TemporaryDirectory() as tmp:
            rc = vislib_cli([
                "init",
                "mail-n2",
                "--profile",
                "business_email",
                "--level",
                "N2",
                "--style",
                "fast_kenji_style",
                "--lessons-dir",
                tmp,
                "--title",
                "ビジネスメール基本",
            ])
            self.assertEqual(rc, 0)
            lesson_dir = Path(tmp) / "mail-n2"
            yaml_path = lesson_dir / "project.yaml"
            self.assertTrue(yaml_path.exists())

            cfg = load_project_yaml(yaml_path)
            self.assertIsNotNone(cfg)
            self.assertEqual(cfg["profile"], "business_email")
            self.assertEqual(cfg["level"], "N2")
            self.assertEqual(cfg["style_recipe"], "fast_kenji_style")
            self.assertEqual(cfg["short_strategy"], "focus_zoom")
            self.assertEqual(cfg["pedagogy"]["furigana"], "rare_kanji_only")
            self.assertAlmostEqual(cfg["audio"]["speed_scale"], 1.02, places=2)

            L = Lesson(str(lesson_dir / "make_visuals.py"))
            self.assertEqual(L.profile["profile"], "business_email")
            self.assertEqual(L.profile["level"], "N2")


if __name__ == "__main__":
    unittest.main()
