// Tests for the release version check in api_compat.mjs. Run by `bun run check:api`.
import assert from "node:assert/strict";
import { check_compatibility, extract_surface, removed_items } from "./api_compat.mjs";

const entries = { ".": "index.d.ts" };
const surface_of = (files) => extract_surface((path) => files[path], entries);

const released = surface_of({
  "index.d.ts": `export * from "./types.js";\nexport declare function create_chart(): void;\n`,
  "types.d.ts": `export interface series_api { set_data(): void; apply_options(): void; }\nexport type series_kind = "line" | "area";\n`,
});
const baseline = { version: "0.1.1", ...released };
assert.deepEqual(baseline.entries["."], ["create_chart", "series_api", "series_kind"]);
assert.deepEqual(baseline.members.series_api, ["apply_options", "set_data"]);
assert.deepEqual(baseline.members.series_kind, ['"area"', '"line"']);

// A compatible change: an added member and an added name.
const added = surface_of({
  "index.d.ts": `export * from "./types.js";\nexport declare function create_chart(): void;\nexport declare function init_wasm(): void;\n`,
  "types.d.ts": `export interface series_api { set_data(): void; apply_options(): void; update(): void; }\nexport type series_kind = "line" | "area" | "bar";\n`,
});
assert.deepEqual(removed_items(baseline, added), []);
assert.equal(check_compatibility(baseline, added, "0.1.2").ok, true, "an addition with a patch bump must pass");
assert.equal(check_compatibility(baseline, added, "0.1.1").ok, true, "an unreleased addition must pass");

// A breaking change: a removed member, a removed union value and a removed name.
const removed = surface_of({
  "index.d.ts": `export * from "./types.js";\n`,
  "types.d.ts": `export interface series_api { set_data(): void; }\nexport type series_kind = "line";\n`,
});
assert.deepEqual(removed_items(baseline, removed), [". create_chart", "series_api.apply_options", 'series_kind."area"']);
const patch = check_compatibility(baseline, removed, "0.1.2");
assert.equal(patch.ok, false, "a removal with only a patch bump must fail");
assert.equal(patch.needed, "0.2.0");
assert.equal(check_compatibility(baseline, removed, "0.2.0").ok, true, "a removal with a minor bump must pass before 1.0.0");
assert.equal(check_compatibility(baseline, removed, "1.0.0").ok, true);

// Unreleased development: removals pass and are reported as pending.
const pending = check_compatibility(baseline, removed, "0.1.1");
assert.equal(pending.ok, true, "removals must pass while the version equals the baseline");
assert.equal(pending.pending, true);
assert.match(pending.message, /at least 0\.2\.0/);

// A version that goes backwards fails.
assert.equal(check_compatibility(baseline, added, "0.1.0").ok, false, "an older version must fail");

// From 1.0.0 a removal needs a major bump.
const stable = { ...baseline, version: "1.2.3" };
assert.equal(check_compatibility(stable, removed, "1.3.0").ok, false, "a removal with a minor bump must fail from 1.0.0");
assert.equal(check_compatibility(stable, removed, "2.0.0").ok, true);

console.log("release version check tests OK");
