# Versioning and releases

This is the only full description of the version rules for `@tickparse/charts`. Read it before you
change the public API or prepare a release. Other documents link here and only summarize it.

The npm package `@tickparse/charts` is the only published artifact. The Rust crates keep
`publish = false` and are consumed through pinned Git revisions; see
[Rust distribution](public_api.md#rust-distribution).

## Choosing a version number

The version comes from what changed since the last published release. Compare first, then choose.
Never pick a number and then fit the changes to it. If someone asks for a number that these rules do
not allow, stop and say so before changing any file. This applies to people and to coding agents.

The version in `packages/charts/package.json` is never raised per commit. It changes only in the
commit that prepares a release.

### Before 1.0.0

The API can still change.

| Change since the last release | Raise | Example |
| --- | --- | --- |
| Fixes and small compatible additions only | patch | 0.1.1 to 0.1.2 |
| Any breaking change, or a major milestone | minor | 0.1.2 to 0.2.0 |

### From 1.0.0

| Change since the last release | Raise | Example |
| --- | --- | --- |
| Fixes only | patch | 1.0.0 to 1.0.1 |
| New features that keep existing code working | minor | 1.0.1 to 1.1.0 |
| Any breaking change | major | 1.1.0 to 2.0.0 |

## What counts as breaking

A change is breaking when a host that worked with the last release can stop compiling, behave
differently or fail to load its data without changing its own code.

| Kind of change | Example |
| --- | --- |
| A public name is removed or renamed | `createChart` is removed and only `create_chart` remains |
| A member is removed | `series_api.setData` is removed |
| A union value is removed | `series_kind` no longer accepts `"brushable_area"` |
| A type changes | a method that returned `number` can now return `null` |
| A default changes | the stylesheet switches from light to dark unless the host asks otherwise |
| Behavior changes | a keyboard shortcut now does something else |
| Input becomes stricter | `add_series` now throws for a `pane` of `1.5` that it used to accept |
| An event changes | a subscriber stops being called for an action, or receives a different payload |
| An error changes | a failure reports a different `ChartError` code, or a call that succeeded now throws |
| Saved data stops loading | a chart state or drawings document from an earlier release is rejected |

Fixing a bug is not breaking when the old behavior contradicted the documentation. Say so in the
release notes anyway if a host could have depended on it.

Adding a name, a member, an optional option or a drawing or series kind is compatible. Changing what
an existing kind means is breaking.

## Saved data has its own version

Saved data carries a `schema_version` that is separate from the package version.

| Format | `schema` | `schema_version` | Owner |
| --- | --- | --- | --- |
| Chart state, financial | `charts-state` | 1 | [persistence.rs](../crates/charts_engine/src/persistence.rs) |
| Chart state, general or mixed | `charts-state` | 2 | [persistence.rs](../crates/charts_engine/src/persistence.rs) |
| Chart state with engine studies | `charts-state` | 3 | [persistence.rs](../crates/charts_engine/src/persistence.rs) |
| Drawings document | `charts-drawings` | 1 | [document.rs](../crates/charts_engine/src/drawings/document.rs) |

[public_api.md](public_api.md#persistence-v1-and-v2) describes each format.

- Raise `schema_version` when an earlier release would misread the new output, or when the meaning of
  an existing field changes. An optional field that earlier releases can safely ignore does not need
  a new number.
- Every release must load the data that earlier releases saved. Keep a reader for each released
  `schema_version` and test it with a document saved by that release, such as the
  [V1 fixtures](../crates/charts_engine/fixtures/persistence).
- A version the library does not know fails with `persistence_version_error` and leaves the chart
  unchanged.
- Removing a reader for released data is a breaking change and needs the owner's approval.

Clipboard data (`copy_drawings`) and drawing sync payloads have no `schema_version`. Treat them as
short-lived, but keep loading what the previous release produced.

## The API check

`bun run check:api` runs two checks on the built declarations in `packages/charts/dist`:

1. The declaration snapshot in `packages/charts/api/public_api_v1.json` fails on any change to a
   public declaration file. After you review the change, run `bun run update:api`.
2. The release check compares the public names and members with
   `packages/charts/api/release_baseline.json`, which lists what the last published release exported.
   It records every name of each package entry (`.`, `./react`, `./complete`, `./complete/react`),
   the members of each exported interface, class, enum and object type, and the values of each
   exported literal union.

The release check works like this:

| `package.json` version | Result |
| --- | --- |
| Equal to the baseline version (development before a release) | Passes, and prints each removed name or member and the version the next release needs |
| Newer, and nothing was removed | Passes |
| Newer, and something was removed, but the bump is too small | Fails |
| Older than the baseline version | Fails |

A removal needs a minor bump before 1.0.0 (0.1.1 to 0.2.0) and a major bump from 1.0.0 (1.2.3 to
2.0.0). Development commits pass so that CI stays green while breaking changes collect under
Unreleased. The check enforces the rule in the commit that raises the version, and again in
`prepublishOnly` during the publish. npm itself refuses a version that was already published.

The tests in `packages/charts/scripts/api_compat_test.mjs` run first, as part of `check:api`.

### What the check cannot detect

The check compares names only. Compare everything else by hand, using the tests, the changelog and
`git diff v<last version>` before you choose the version:

- a changed type of a member or name that still exists, including a parameter that became required
  or a return type that can now be `null`;
- changed defaults, behavior, events, error codes and stricter input;
- what option values mean, such as a string option that accepts the same values with a new effect;
- members of types that are written inline, such as a function's parameter object or a mapped type;
- the WebAssembly exports of `charts_wasm` and the Rust crates' API;
- saved-data formats (see [Saved data has its own version](#saved-data-has-its-own-version));
- the stylesheet `design.css`, its class names and custom properties.

## Before 1.0.0 can be released

All of these must be true:

- The public API is settled.
- Both Tickparse apps run on the engine.
- Saved data has been tested across an upgrade.
- WebGPU, native and real-phone checks have passed.
- At least one outside customer uses the library.

## Release steps

1. Compare the public API with the last published release. `bun run check:api` prints the removed
   names and members; check the rest by hand (see
   [What the check cannot detect](#what-the-check-cannot-detect)).
2. Choose the version from that comparison, using the rules above, and set it in
   `packages/charts/package.json`. `bun run check:api` must pass with the new version.
3. Write the release notes and upgrade steps in
   [the changelog](../packages/charts/CHANGELOG.md). Mark every breaking change.
4. Run all the gates in [AGENTS.md](../AGENTS.md#verification-and-delivery) and the browser tests.
5. Get the owner's approval.
6. Tag the release commit `v<version>` and push the tag.
7. After the package is published, run `bun run build` and `bun run update:api-baseline`, then
   commit the new `release_baseline.json`. Do this in a later commit, not the release commit:
   while the version equals the baseline, the release check only reports removals.

**Pushing a `v<version>` tag starts the npm publish** in
[publish.yml](../.github/workflows/publish.yml). The workflow fails when the tag does not match the
version in `packages/charts/package.json` or when the commit has not passed CI. It can also be
started by hand (`workflow_dispatch`); then it publishes the version in `package.json` and creates
the tag itself, so do not start it without the same approval.

Never reuse a published version number, even for a release that was withdrawn. If a release is
wrong, fix it in a new version.
