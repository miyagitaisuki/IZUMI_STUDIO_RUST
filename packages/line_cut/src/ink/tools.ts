// Dụng cụ vẽ: mỗi dụng cụ là một preset độ dày, độ mờ, độ rung và hạt.
import type { InkTool } from './schema';

export interface ToolSpec {
  /** Hệ số nhân độ dày nét (so với cỡ nét cơ sở). */
  widthFactor: number;
  /** Độ đục của nét, 0..1. */
  opacity: number;
  /** Biên độ rung tay mặc định (px) khi style.jitter không được đặt. */
  jitter: number;
  /** Có hạt phấn (nét đứt quãng, lốm đốm) hay không. */
  grain: boolean;
}

export const TOOL_SPECS: Record<InkTool, ToolSpec> = {
  chalk: { widthFactor: 1, opacity: 0.92, jitter: 1.2, grain: true },
  marker: { widthFactor: 2.2, opacity: 0.6, jitter: 0.6, grain: false },
  pen: { widthFactor: 0.6, opacity: 1, jitter: 0.3, grain: false },
};

export const DEFAULT_TOOL: InkTool = 'chalk';
