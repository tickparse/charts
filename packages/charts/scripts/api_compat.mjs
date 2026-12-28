// Public API comparison against the last published release. See docs/versioning.md.
import { posix } from "node:path";
import { API } from "typescript/sync";
import { SyntaxKind } from "typescript/ast";

/** Package entries and the declaration file each one exposes. */
export const ENTRIES = {
  ".": "index.d.ts",
  "./react": "react.d.ts",
  "./complete": "complete.d.ts",
  "./complete/react": "complete_react.d.ts",
};

const has_modifier = (node, kind) => node.modifiers?.some((modifier) => modifier.kind === kind) ?? false;

function declared_names(statement) {
  switch (statement.kind) {
    case SyntaxKind.InterfaceDeclaration:
    case SyntaxKind.TypeAliasDeclaration:
    case SyntaxKind.ClassDeclaration:
    case SyntaxKind.FunctionDeclaration:
    case SyntaxKind.EnumDeclaration:
    case SyntaxKind.ModuleDeclaration:
      return statement.name?.text === undefined ? [] : [statement.name.text];
    case SyntaxKind.VariableStatement:
      return statement.declarationList.declarations.map((declaration) => declaration.name.text);
    default:
      return [];
  }
}

function member_name(member) {
  if (member.name === undefined || member.name.kind === SyntaxKind.PrivateIdentifier) return undefined;
  if (has_modifier(member, SyntaxKind.PrivateKeyword)) return undefined;
  return member.name.text;
}

// Members of a type: object members, and the values of a literal union such as `series_kind`.
function type_members(type, out) {
  if (type === undefined) return;
  switch (type.kind) {
    case SyntaxKind.TypeLiteral:
      for (const member of type.members) {
        const name = member_name(member);
        if (name !== undefined) out.add(name);
      }
      break;
    case SyntaxKind.UnionType:
    case SyntaxKind.IntersectionType:
      for (const part of type.types) type_members(part, out);
      break;
    case SyntaxKind.ParenthesizedType:
      type_members(type.type, out);
      break;
    case SyntaxKind.LiteralType:
      if (type.literal?.text !== undefined) out.add(JSON.stringify(type.literal.text));
      break;
  }
}

function statement_members(statement, name, out) {
  switch (statement.kind) {
    case SyntaxKind.InterfaceDeclaration:
    case SyntaxKind.ClassDeclaration:
    case SyntaxKind.EnumDeclaration:
      for (const member of statement.members) {
        const member_text = member_name(member);
        if (member_text !== undefined) out.add(member_text);
      }
      break;
    case SyntaxKind.TypeAliasDeclaration:
      type_members(statement.type, out);
      break;
    case SyntaxKind.VariableStatement:
      for (const declaration of statement.declarationList.declarations) {
        if (declaration.name.text === name) type_members(declaration.type, out);
      }
      break;
  }
}

/**
 * Reads the public surface of a declaration tree: the names each entry exports and the members of
 * each exported interface, class, enum, object type and literal union.
 * `read_file(path)` returns the text of a path relative to the tree root, or undefined.
 */
export function extract_surface(read_file, entries = ENTRIES) {
  const api = new API();
  const parsed = new Map();
  const exports_by_file = new Map();
  const leases = [];
  try {
    const parse = (file) => {
      if (!parsed.has(file)) {
        const text = read_file(file);
        if (text === undefined) {
          parsed.set(file, undefined);
        } else {
          const lease = api.createSourceFile(`/${file}`, text);
          leases.push(lease);
          parsed.set(file, [...lease.sourceFile.statements]);
        }
      }
      return parsed.get(file);
    };
    const target = (file, specifier) => posix.join(posix.dirname(file), specifier).replace(/\.js$/, ".d.ts");

    // Maps each exported name of `file` to the file and local name that declare it.
    const exports_of = (file) => {
      if (exports_by_file.has(file)) return exports_by_file.get(file);
      const result = new Map();
      exports_by_file.set(file, result);
      const statements = parse(file);
      if (statements === undefined) return result;
      const local = new Set(statements.flatMap(declared_names));
      const imported = new Map();
      for (const statement of statements) {
        const bindings = statement.kind === SyntaxKind.ImportDeclaration ? statement.importClause?.namedBindings : undefined;
        for (const element of bindings?.elements ?? []) {
          imported.set(element.name.text, { file: target(file, statement.moduleSpecifier.text), name: (element.propertyName ?? element.name).text });
        }
      }
      const site_of = (from, name) => {
        const site = exports_of(from).get(name);
        return site ?? { file: from, name, external: parse(from) === undefined };
      };
      const stars = [];
      for (const statement of statements) {
        if (statement.kind === SyntaxKind.ExportDeclaration) {
          const from = statement.moduleSpecifier === undefined ? undefined : target(file, statement.moduleSpecifier.text);
          const clause = statement.exportClause;
          if (clause === undefined) {
            stars.push(from);
          } else if (clause.kind === SyntaxKind.NamespaceExport) {
            result.set(clause.name.text, { file: from, namespace: true });
          } else {
            for (const element of clause.elements) {
              const source_name = (element.propertyName ?? element.name).text;
              let site;
              if (from !== undefined) site = site_of(from, source_name);
              else if (local.has(source_name)) site = { file, name: source_name };
              else if (imported.has(source_name)) site = site_of(imported.get(source_name).file, imported.get(source_name).name);
              else throw new Error(`${file}: cannot resolve exported name ${source_name}`);
              result.set(element.name.text, site);
            }
          }
        } else if (has_modifier(statement, SyntaxKind.ExportKeyword)) {
          for (const name of declared_names(statement)) result.set(name, { file, name });
        }
      }
      for (const from of stars) {
        for (const [name, site] of exports_of(from)) {
          if (name !== "default" && !result.has(name)) result.set(name, site);
        }
      }
      return result;
    };

    const members_of = (site) => {
      const out = new Set();
      if (site.namespace) {
        for (const name of exports_of(site.file).keys()) out.add(name);
      } else if (!site.external) {
        for (const statement of parse(site.file) ?? []) {
          if (declared_names(statement).includes(site.name)) statement_members(statement, site.name, out);
        }
      }
      return [...out].sort();
    };

    const surface = { entries: {}, members: {} };
    const owner = new Map();
    for (const [entry, file] of Object.entries(entries)) {
      const names = exports_of(file);
      if (parse(file) === undefined) throw new Error(`missing declaration file ${file} for entry ${entry}`);
      surface.entries[entry] = [...names.keys()].sort();
      for (const [name, site] of names) {
        const key = `${site.file}:${site.name ?? name}`;
        if (owner.has(name) && owner.get(name) !== key) {
          throw new Error(`exported name ${name} has two different declarations: ${owner.get(name)} and ${key}`);
        }
        owner.set(name, key);
        const members = members_of(site);
        if (members.length > 0) surface.members[name] = members;
      }
    }
    surface.members = Object.fromEntries(Object.entries(surface.members).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
    return surface;
  } finally {
    for (const lease of leases) lease.dispose();
    api.close();
  }
}

/** Lists every public name and member of `baseline` that `current` no longer has. */
export function removed_items(baseline, current) {
  const removed = [];
  for (const [entry, names] of Object.entries(baseline.entries)) {
    const kept = new Set(current.entries[entry] ?? []);
    if (current.entries[entry] === undefined) removed.push(`entry ${entry}`);
    for (const name of names) if (current.entries[entry] !== undefined && !kept.has(name)) removed.push(`${entry} ${name}`);
  }
  for (const [name, members] of Object.entries(baseline.members)) {
    const still_exported = Object.values(current.entries).some((names) => names.includes(name));
    if (!still_exported) continue;
    const kept = new Set(current.members[name] ?? []);
    for (const member of members) if (!kept.has(member)) removed.push(`${name}.${member}`);
  }
  return removed;
}

function parse_version(text) {
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(text);
  if (!match) throw new Error(`version ${text} is not major.minor.patch`);
  return match.slice(1).map(Number);
}

const compare_versions = (a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

/** The smallest version that may follow `released` when public names or members were removed. */
export function breaking_version(released) {
  const [major, minor] = parse_version(released);
  return major === 0 ? `0.${minor + 1}.0` : `${major + 1}.0.0`;
}

/**
 * Checks `version` against the release `baseline` and the `current` surface.
 * While `version` equals the baseline version (development before a release), removals pass and
 * are reported as pending.
 */
export function check_compatibility(baseline, current, version) {
  const removed = removed_items(baseline, current);
  const order = compare_versions(parse_version(version), parse_version(baseline.version));
  const needed = removed.length > 0 ? breaking_version(baseline.version) : undefined;
  const result = { ok: true, removed, needed, pending: false, message: "" };
  if (order < 0) {
    return { ...result, ok: false, message: `version ${version} is older than the released ${baseline.version}` };
  }
  if (order === 0) {
    return {
      ...result,
      pending: removed.length > 0,
      message: removed.length > 0
        ? `${removed.length} public names or members removed since ${baseline.version}; the next release must be at least ${needed}`
        : `no public names or members removed since ${baseline.version}`,
    };
  }
  if (needed !== undefined && compare_versions(parse_version(version), parse_version(needed)) < 0) {
    return { ...result, ok: false, message: `${removed.length} public names or members removed since ${baseline.version}; version ${version} must be at least ${needed}` };
  }
  return { ...result, message: `version ${version} is allowed after ${baseline.version}` };
}

/** Serializes a release baseline with one line per entry and per name, to keep diffs readable. */
export function format_baseline(version, surface) {
  const block = (object) => Object.entries(object)
    .map(([key, list]) => `    ${JSON.stringify(key)}: ${JSON.stringify(list)}`)
    .join(",\n");
  return `{\n  "schema": 1,\n  "version": ${JSON.stringify(version)},\n  "entries": {\n${block(surface.entries)}\n  },\n  "members": {\n${block(surface.members)}\n  }\n}\n`;
}
