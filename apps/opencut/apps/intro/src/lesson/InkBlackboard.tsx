import { C } from "./theme";
import React from "react";
import { InkKanji, InkMark, InkWrite } from "line_cut";
import type { KanjiInk, MarkInk, TextLayout, WriteInk } from "line_cut/core";
import type { PreparedKanji } from "line_cut/node";

export type InkBoardRect = {
  left: number;
  top: number;
  width: number;
  height: number;
};

export type InkLayerProps = {
  inks?: { ink: WriteInk; layout: TextLayout }[];
  marks?: MarkInk[];
  kanjis?: { ink: KanjiInk; prep: PreparedKanji }[];
};

export type InkBlackboardProps = InkLayerProps & {
  width: number;
  height: number;
  board: InkBoardRect;
};

/** Khung bảng đen mặc định cho Lesson 16:9 (1920x1080): vùng trên-trái, chừa chỗ cho cô Izumi bên phải và hộp thoại ở đáy. */
export const LESSON_BOARD_RECT: InkBoardRect = {
  left: 70,
  top: 56,
  width: 1120,
  height: 680,
};

/**
 * Khung bảng đen riêng (#2b3a33) kèm các lớp nét vẽ tay line_cut.
 * Giữ nguyên bối cảnh và nhân vật xung quanh thay vì phủ kín toàn màn hình.
 */
export const InkBlackboard: React.FC<InkBlackboardProps> = ({ inks, marks, kanjis, width, height, board }) => {
  if (!inks?.length && !marks?.length && !kanjis?.length) return null;
  return (
    <>
      <div
        style={{
          position: "absolute",
          left: board.left,
          top: board.top,
          width: board.width,
          height: board.height,
          background: C.chalk,
          borderRadius: 24,
          border: "6px solid #8c6239",
          boxShadow: "0 14px 36px rgba(15, 23, 42, 0.28)",
        }}
      />
      {inks?.map((it, k) => (
        <InkWrite key={`w${k}`} ink={it.ink} layout={it.layout} width={width} height={height} />
      ))}
      {kanjis?.map((k, j) => (
        <InkKanji key={`k${j}`} ink={k.ink} {...k.prep} width={width} height={height} />
      ))}
      {marks?.map((m, k) => (
        <InkMark key={`m${k}`} ink={m} width={width} height={height} />
      ))}
    </>
  );
};
