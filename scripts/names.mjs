#!/usr/bin/env node
// The application's names (D36): `[workspace.metadata]` in the root Cargo.toml, which
// `crates/brand` reads for the code. The CI reads them here, as it reads the version from
// `version.mjs`: `node scripts/names.mjs slug`.

import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

/** Every `key = "value"` of the table `[section]`; empty when the manifest has none. */
function table(cargoToml, section) {
  const values = {};
  let inside = false;
  for (const line of cargoToml.split('\n')) {
    const header = line.match(/^\s*\[([^\]]+)\]\s*$/);
    if (header) {
      inside = header[1].trim() === section;
      continue;
    }
    const value = inside && line.match(/^\s*([a-z-]+)\s*=\s*"([^"]*)"/);
    if (value) {
      values[value[1]] = value[2];
    }
  }
  return values;
}

/** Every `key = "value"` of `[workspace.metadata]`; empty when the section is not there. */
export function workspaceNames(cargoToml) {
  return table(cargoToml, 'workspace.metadata');
}

/** The repository the application is built from, `[workspace.package] repository`; throws when there is none. */
export function repository(cargoToml) {
  const value = table(cargoToml, 'workspace.package').repository;
  if (value === undefined) {
    throw new Error('no repository in [workspace.package] of Cargo.toml');
  }
  return value;
}

/** The value of `key`; throws when the manifest has none. */
export function name(cargoToml, key) {
  const value = workspaceNames(cargoToml)[key];
  if (value === undefined) {
    throw new Error(`no ${key} in [workspace.metadata] of Cargo.toml`);
  }
  return value;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    console.log(name(readFileSync('Cargo.toml', 'utf8'), process.argv[2]));
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
