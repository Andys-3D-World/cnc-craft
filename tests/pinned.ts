// Pinned answers for tests whose old TypeScript twin is gone: the expected values were written once from that twin
// (tests/fixtures/<name>-pinned.json.gz) and Rust must still give exactly them. `make` is only used to write the file
// the first time (or with UPDATE_FIXTURES=1); without a file and without `make` the test fails.
// JSON can't tell -0 from 0, so -0 is stored as the marker "__-0__" and read back as -0.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";

const NEG0 = "__-0__";
const keep = (_k: string, v: unknown) => (Object.is(v, -0) ? NEG0 : v);
const back = (_k: string, v: unknown) => (v === NEG0 ? -0 : v);

export function pinned<T>(name: string, make?: () => T): T {
  const file = new URL(`./fixtures/${name}-pinned.json.gz`, import.meta.url);
  if (make && (process.env.UPDATE_FIXTURES === "1" || !existsSync(file))) {
    const text = JSON.stringify(make(), keep);
    writeFileSync(file, gzipSync(text));
    return JSON.parse(text, back);
  }
  return JSON.parse(gunzipSync(readFileSync(file)).toString(), back);
}
