/** Nền video có nhân vật (shot Blender): quy ước dạt trái chung cho các thẻ nội dung 16:9. */

/** Mép phải tối đa (px, khung 1920) của vùng nội dung khi nhân vật chiếm nửa phải. */
export const DOCK_RIGHT = 1060;

export const isCharacterShot = (background: unknown): boolean =>
  typeof background === "string" && /^blender-shots\/.*\.(mp4|webm|mov)$/i.test(background);
