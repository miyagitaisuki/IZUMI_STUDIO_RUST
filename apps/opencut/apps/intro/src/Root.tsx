import { Composition } from "remotion";
import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/500.css";
import "@fontsource/be-vietnam-pro/700.css";
import "@fontsource/be-vietnam-pro/800.css";

import { Intro, LEAD_IN, TAIL } from "./Intro";
import type { IntroProps } from "./types";
import { Lesson } from "./lesson/Lesson";
import { Short, type ShortProps } from "./lesson/Short";
import { ShortThumbnail, Thumbnail, type ThumbnailProps } from "./lesson/Thumbnail";
import type { LessonProps } from "./lesson/types";
import { CharacterPV } from "./pv/CharacterPV";
import { CharacterPVThumb } from "./pv/CharacterPVThumb";
import type { CharacterPvProps, CharacterPvThumbProps } from "./pv/types";
import sample from "../scenes/sample.props.json";

const FPS = 30;

const lessonDefaults: LessonProps = {
  duration: 6,
  segments: [{ start: 0, end: 6, cues: [0, 0], scene: { template: "keyword", keyword: "文法", caption: "Ngữ pháp" } }],
};

export const Root: React.FC = () => (
  <>
    <Composition
      id="Intro"
      component={Intro}
      width={1920}
      height={1080}
      fps={FPS}
      durationInFrames={150}
      defaultProps={sample as unknown as IntroProps}
      // As long as the voice, with a moment before and after.
      calculateMetadata={({ props }) => ({
        durationInFrames: Math.ceil((LEAD_IN + Math.max(props.voiceSeconds, 2) + TAIL) * FPS),
      })}
    />
    <Composition
      id="Lesson"
      component={Lesson}
      width={1920}
      height={1080}
      fps={FPS}
      durationInFrames={FPS * 6}
      defaultProps={lessonDefaults}
      calculateMetadata={({ props }) => ({ durationInFrames: Math.max(1, Math.ceil(props.duration * FPS)) })}
    />
    <Composition
      id="LessonShort"
      component={Lesson}
      width={1080}
      height={1920}
      fps={FPS}
      durationInFrames={FPS * 6}
      defaultProps={{ ...lessonDefaults, aspect: "9:16" }}
      calculateMetadata={({ props }) => ({ durationInFrames: Math.max(1, Math.ceil(props.duration * FPS)) })}
    />
    <Composition
      id="Thumbnail"
      component={Thumbnail}
      width={1280}
      height={720}
      fps={FPS}
      durationInFrames={1}
      defaultProps={{ title: "第{だい}5課{か}", subtitle: "Ngữ pháp", badge: "N5" } as ThumbnailProps}
    />
    <Composition
      id="ShortThumbnail"
      component={ShortThumbnail}
      width={1080}
      height={1920}
      fps={FPS}
      durationInFrames={1}
      defaultProps={{ lessonLabel: "BÀI 15", seriesLabel: "Minna no Nihongo", topic: "Xin phép", ribbon: "〜てもいいです", examples: [], short: true } as ThumbnailProps}
    />
    <Composition
      id="Short"
      component={Short}
      width={1080}
      height={1920}
      fps={FPS}
      durationInFrames={FPS * 30}
      defaultProps={{ duration: 30, title: "Ngữ pháp", parts: [{ text: "A" }, { text: "B" }], items: [] } as ShortProps}
      calculateMetadata={({ props }) => ({ durationInFrames: Math.max(1, Math.ceil(props.duration * FPS)) })}
    />
    <Composition
      id="CharacterPV"
      component={CharacterPV}
      width={1920}
      height={1080}
      fps={FPS}
      durationInFrames={FPS * 90}
      defaultProps={{
        locale: "vi",
        duration: 90,
        brandTitle: { vi: "Tiếng Nhật cùng cô Izumi", en: "Japanese with Izumi" },
        brandSubtitle: { vi: "Visual Novel Channel PV", en: "Visual Novel Channel PV" },
        openingTagline: { vi: "Đồng hành từ N5 đến công sở Nhật Bản", en: "From N5 Basics to Real-World Business Japanese" },
        openingFallbackBg: "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp",
        openingEnd: 13.8,
        characters: [
          {
            id: "izumi",
            roleId: "1",
            numberLabel: "01",
            kanjiName: "泉{いずみ}",
            honorificJp: "いずみ先生{せんせい}",
            romaji: "IZUMI SENSEI",
            speakerTag: { vi: "Cô giáo Izumi", en: "Izumi-sensei" },
            accentColor: "#ec4899",
            accentDark: "#9d174d",
            accentSoft: "#fdf2f8",
            actStart: 13.8,
            actEnd: 31.8,
            backgrounds: ["scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp"],
            poses: [{ atSec: 13.8, sprite: "izumi-vn/izumi_teacher/O01_pointing.png" }],
            roleLabel: { vi: "Cô giáo hướng dẫn", en: "Lead Sensei" },
            specialtyLabel: { vi: "Ngữ pháp & JLPT", en: "Grammar & JLPT" },
            personalityHobbyLabel: { vi: "Tận tâm • Mê trà matcha", en: "Caring • Matcha fan" },
            quoteJp: "「分{わ}かるまで練習{れんしゅう}しましょう！」",
            quoteTranslation: { vi: "Cùng luyện tập nhé!", en: "Let's practice together!" },
          },
          {
            id: "fumi",
            roleId: "2",
            numberLabel: "02",
            kanjiName: "文{ふみ}",
            honorificJp: "ふみ先輩{せんぱい}",
            romaji: "FUMI SENPAI",
            speakerTag: { vi: "Đàn anh Fumi", en: "Fumi-senpai" },
            accentColor: "#2563eb",
            accentDark: "#1e3a8a",
            accentSoft: "#eff6ff",
            actStart: 31.8,
            actEnd: 49.4,
            backgrounds: ["scenes/background/modern_japanese_office_interior_b299132a.webp"],
            poses: [{ atSec: 31.8, sprite: "fumi-vn/fumi_office/O01_neutral.png" }],
            roleLabel: { vi: "Đàn anh công sở", en: "Office Senpai" },
            specialtyLabel: { vi: "Kính ngữ & Email", en: "Keigo & Business Mail" },
            personalityHobbyLabel: { vi: "Điềm đạm • Thích cà phê", en: "Calm • Coffee lover" },
            quoteJp: "「相手{あいて}への気遣{きづか}いが大事{だいじ}だ。」",
            quoteTranslation: { vi: "Sự tinh tế tạo nên công việc tốt.", en: "Thoughtfulness makes great work." },
          },
          {
            id: "hana",
            roleId: "3",
            numberLabel: "03",
            kanjiName: "花音{はな}",
            honorificJp: "はなちゃん",
            romaji: "HANA",
            speakerTag: { vi: "Hậu bối Hana", en: "Hana" },
            accentColor: "#f97316",
            accentDark: "#9a3412",
            accentSoft: "#fff7ed",
            actStart: 49.4,
            actEnd: 68.8,
            backgrounds: ["scenes/background/japanese_office_desk_workstation_f19018e5.webp"],
            poses: [{ atSec: 49.4, sprite: "hana-vn/hana_office/O01_happy.png" }],
            roleLabel: { vi: "Hậu bối năng động", en: "Energetic Kouhai" },
            specialtyLabel: { vi: "Hội thoại & Lỗi thường gặp", en: "Daily Kaiwa & Learner Traps" },
            personalityHobbyLabel: { vi: "Tươi tắn • Mê bánh dâu", en: "Cheerful • Strawberry cake fan" },
            quoteJp: "「一歩{いっぽ}ずつ上手{じょうず}になろう！」",
            quoteTranslation: { vi: "Giỏi lên từng bước nhé!", en: "Step by step!" },
          },
        ],
        reunion: {
          start: 68.8,
          splitEnd: 74.55,
          ctaStart: 83.75,
          end: 88.12,
          fallbackBg: "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
          trioSprites: [
            "fumi-vn/fumi_casual/O01_neutral.png",
            "izumi-vn/izumi_casual/O01_smile.png",
            "hana-vn/hana_office/O01_happy.png",
          ],
          splitBanner: { vi: "BỘ BA ĐỒNG HÀNH CÙNG BẠN", en: "YOUR THREE COMPANIONS" },
          ctaBadge: { vi: "BẮT ĐẦU HÀNH TRÌNH NGAY HÔM NAY", en: "START YOUR JOURNEY TODAY" },
          ctaTitle: { vi: "Tiếng Nhật cùng cô Izumi", en: "Japanese with Izumi" },
          ctaSub: { vi: "Ngữ pháp • JLPT • Tiếng Nhật công sở", en: "Grammar • JLPT • Business Japanese" },
          subscribeButton: { vi: "ĐĂNG KÝ KÊNH", en: "SUBSCRIBE" },
        },
        cues: [],
      } as CharacterPvProps}
      calculateMetadata={({ props }) => ({
        durationInFrames: Math.max(1, Math.ceil(props.duration * FPS)),
      })}
    />
    <Composition
      id="CharacterPVThumb"
      component={CharacterPVThumb}
      width={1280}
      height={720}
      fps={FPS}
      durationInFrames={1}
      defaultProps={{
        locale: "vi",
        brandTitle: { vi: "Tiếng Nhật cùng cô Izumi", en: "Japanese with Izumi" },
        headlineTop: { vi: "LÀM QUEN NGAY", en: "MEET THE CAST" },
        headlineMain: { vi: "BỘ BA ĐỒNG HÀNH!", en: "YOUR 3 COMPANIONS!" },
        ribbonText: { vi: "Visual Novel Channel Trailer", en: "Visual Novel Channel Trailer" },
        background: "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
        trioSprites: [
          "fumi-vn/fumi_casual/O01_neutral.png",
          "izumi-vn/izumi_casual/O01_smile.png",
          "hana-vn/hana_office/O01_happy.png",
        ],
        characterBadges: [
          { nameJp: "ふみ", tag: { vi: "Công sở", en: "Business" }, color: "#3b82f6" },
          { nameJp: "泉{いずみ}", tag: { vi: "Ngữ pháp", en: "Sensei" }, color: "#ec4899" },
          { nameJp: "花音{はな}", tag: { vi: "Hội thoại", en: "Kaiwa" }, color: "#f97316" },
        ],
      } as CharacterPvThumbProps}
    />
  </>
);
