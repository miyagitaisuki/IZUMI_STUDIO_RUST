// Vùng tránh UI của Shorts 9:16 (R12). Đơn vị px trên khung 1080×1920.

export interface SafeZone {
  top: number;
  bottom: number;
  right: number;
  left: number;
}

/** Shorts: trên 200 px, dưới 640 px, phải 200 px (theo README). */
export const SHORTS_UI_MARGIN: SafeZone = { top: 200, bottom: 640, right: 200, left: 0 };

export interface PxBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Trả về các lý do ink đè vào vùng UI (rỗng nếu an toàn). */
export function safeZoneViolations(box: PxBox, width: number, height: number, zone: SafeZone = SHORTS_UI_MARGIN): string[] {
  const out: string[] = [];
  if (box.y < zone.top) out.push(`cao hơn ${zone.top}px phía trên (y=${Math.round(box.y)})`);
  if (box.y + box.h > height - zone.bottom) out.push(`thấp hơn ${height - zone.bottom}px phía dưới (y+h=${Math.round(box.y + box.h)})`);
  if (box.x + box.w > width - zone.right) out.push(`lấn ${zone.right}px phía phải (x+w=${Math.round(box.x + box.w)})`);
  if (box.x < zone.left) out.push(`lấn phía trái (x=${Math.round(box.x)})`);
  return out;
}
