// Pinned answers for tests whose old TypeScript twin is gone: the expected values were written once from that twin
// (tests/fixtures/<name>-pinned.json.gz) and Rust must still give exactly them. `make` is only used to write the file
// the first time (or with UPDATE_FIXTURES=1); without a file and without `make` the test fails.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";

export function pinned<T>(name: string, make?: () => T): T {
  const file = new URL(`./fixtures/${name}-pinned.json.gz`, import.meta.url);
  if (make && (process.env.UPDATE_FIXTURES === "1" || !existsSync(file))) {
    const v = make();
    writeFileSync(file, gzipSync(JSON.stringify(v)));
    return JSON.parse(JSON.stringify(v));
  }
  return JSON.parse(gunzipSync(readFileSync(file)).toString());
}
