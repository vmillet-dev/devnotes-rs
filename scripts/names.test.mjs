import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { describe, it } from 'node:test';

import { name, repository, workspaceNames } from './names.mjs';

const TOML = `[workspace]
members = ["crates/app"]

[workspace.package]
version = "1.2.3"
repository = "https://example.org/some-app"

[workspace.metadata]
display-name = "Some App"
slug = "some-app"

[workspace.dependencies]
slug = { version = "1" }
`;

describe('names', () => {
  it('reads every value of [workspace.metadata], and nothing outside it', () => {
    assert.deepEqual(workspaceNames(TOML), { 'display-name': 'Some App', slug: 'some-app' });
  });

  it('refuses a name the manifest does not hold', () => {
    assert.equal(name(TOML, 'slug'), 'some-app');
    assert.throws(() => name(TOML, 'site'), /no site in \[workspace.metadata\]/);
  });

  it('reads the repository from [workspace.package], and refuses a manifest without one', () => {
    assert.equal(repository(TOML), 'https://example.org/some-app');
    assert.throws(() => repository('[workspace.package]\nversion = "1.2.3"\n'), /no repository/);
  });

  it('reads the six names of the repository', () => {
    const names = workspaceNames(readFileSync('Cargo.toml', 'utf8'));
    const keys = ['display-name', 'author-handle', 'slug', 'identifier', 'file-extension', 'site'];
    assert.deepEqual(Object.keys(names).sort(), keys.sort());
  });
});
