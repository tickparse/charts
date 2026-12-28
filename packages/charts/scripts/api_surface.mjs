import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { check_compatibility, extract_surface, format_baseline } from "./api_compat.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const dist = join(root, "dist");
const snapshot_path = join(root, "api", "public_api_v1.json");
assert.ok(existsSync(dist), "dist is missing; run npm run build first");

const walk = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
  const path = join(dir, entry.name);
  return entry.isDirectory() ? walk(path) : [path];
});
const public_declarations = new Set([
  "accessibility.d.ts", "build_variant.d.ts", "builtin_plugins.d.ts", "canvas_plugins.d.ts",
  "complete.d.ts", "complete_react.d.ts", "custom_series.d.ts", "errors.d.ts", "feature_series.d.ts", "general_components.d.ts", "grid.d.ts", "index.d.ts", "offscreen.d.ts",
  "primitive_features.d.ts", "primitives.d.ts", "react.d.ts", "shortcuts.d.ts", "theme.d.ts", "types.d.ts",
]);
const files = walk(dist)
  .filter((path) => path.endsWith(".d.ts"))
  .filter((path) => public_declarations.has(relative(dist, path).replaceAll("\\", "/")))
  .sort()
  .map((path) => {
    const text = readFileSync(path, "utf8").replaceAll("\r\n", "\n");
    return {
      path: relative(dist, path).replaceAll("\\", "/"),
      bytes: Buffer.byteLength(text),
      sha256: createHash("sha256").update(text).digest("hex"),
    };
  });
const snapshot = `${JSON.stringify({ schema: 1, files }, null, 2)}\n`;

const baseline_path = join(root, "api", "release_baseline.json");
const version = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;
const read_dist = (path) => {
  const file = join(dist, path);
  return existsSync(file) ? readFileSync(file, "utf8") : undefined;
};

if (process.argv.includes("--release-baseline")) {
  writeFileSync(baseline_path, format_baseline(version, extract_surface(read_dist)));
  console.log(`updated ${baseline_path} for released version ${version}`);
} else if (process.argv.includes("--update")) {
  writeFileSync(snapshot_path, snapshot);
  console.log(`updated ${snapshot_path}`);
} else {
  assert.equal(readFileSync(snapshot_path, "utf8").replaceAll("\r\n", "\n"), snapshot,
    "public TypeScript declarations changed; review them, then run npm run update:api");
  console.log(`public API snapshot OK (${files.length} declaration files)`);

  const baseline = JSON.parse(readFileSync(baseline_path, "utf8"));
  const result = check_compatibility(baseline, extract_surface(read_dist), version);
  if (result.removed.length > 0) {
    console.log(`removed since ${baseline.version}:\n${result.removed.map((item) => `  ${item}`).join("\n")}`);
  }
  if (!result.ok) {
    console.error(`release version check failed: ${result.message} (see docs/versioning.md)`);
    process.exit(1);
  }
  console.log(`release version check OK: ${result.message}`);
}
