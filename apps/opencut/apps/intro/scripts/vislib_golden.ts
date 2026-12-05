// Golden cho izumi-vislib (Chặng 4 · 4.1): chạy `validate.ts` — nguồn chuẩn — trên các fixture.
// Rust chỉ được báo LỖI là tập con của golden này (bất đối xứng đi lên: TS là mức sàn).
//
//   bun run scripts/vislib_golden.ts           ghi lại validate.golden.json
//   bun run scripts/vislib_golden.ts --check   so với file đã commit; lệch thì thoát 1

import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { validate } from "../src/lesson/validate";

const REPO = resolve(import.meta.dir, "../../../../..");
const FIXTURES = join(REPO, "tests/golden_lessons/fixtures/vislib");
const GOLDEN = join(FIXTURES, "validate.golden.json");

const files = readdirSync(FIXTURES)
  .filter((f) => f.endsWith(".visuals.json"))
  .sort();

const golden: Record<string, { errors: string[]; warnings: string[] }> = {};
for (const name of files) {
  const data = JSON.parse(readFileSync(join(FIXTURES, name), "utf8"));
  // cueCount không giới hạn (luật cue theo SRT chưa port ở Rust); ảnh/font coi như có sẵn để không phụ thuộc máy.
  const report = validate(data, Number.MAX_SAFE_INTEGER, () => true, () => true);
  golden[name] = { errors: report.errors, warnings: report.warnings };
}

const text = JSON.stringify(golden, null, 2) + "\n";
if (process.argv.includes("--check")) {
  const committed = existsSync(GOLDEN) ? readFileSync(GOLDEN, "utf8") : "";
  if (committed !== text) {
    console.error(`validate.golden.json lệch validate.ts. Chạy lại: bun run scripts/vislib_golden.ts`);
    process.exit(1);
  }
  console.log(`vislib golden khớp validate.ts (${files.length} fixture)`);
} else {
  writeFileSync(GOLDEN, text);
  console.log(`đã ghi ${GOLDEN} (${files.length} fixture)`);
}
