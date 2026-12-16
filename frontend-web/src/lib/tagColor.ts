/**
 * 標籤顏色工具。
 * 基於標籤名稱產生確定性 HSL 色相，SSR 與客戶端顏色一致（避免 hydration mismatch）。
 */

function tagNameToHue(name: string): number {
  let hash = 5381;
  for (const ch of name) {
    const c = ch.codePointAt(0)!;
    // djb2：hash = hash * 33 + c，依 u32 包裝（對齊 Rust wrapping_add）
    hash = (hash * 33 + c) % 4294967296;
  }
  return hash % 360;
}

/** 回傳 inline style 字串：邊框、文字、背景（對齊 Rust tag_color_style） */
export function tagColorStyle(name: string): string {
  const h = tagNameToHue(name);
  return `border-color: hsl(${h},70%,50%); color: hsl(${h},65%,35%); background-color: hsl(${h},70%,96%);`;
}

/** 書籍詳情標籤較淡配色（同色邊框 + 文字/背景調淡） */
export function tagColorStyleLight(name: string): string {
  const h = tagNameToHue(name);
  return `border-color: hsl(${h},60%,70%); color: hsl(${h},60%,45%); background-color: hsl(${h},60%,97%);`;
}
