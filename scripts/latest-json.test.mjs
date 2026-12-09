import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { describe, it } from 'node:test';

import { manifest } from './latest-json.mjs';
import { name } from './names.mjs';

/** The names of the release's files begin with the application's slug. */
const SLUG = name(readFileSync('Cargo.toml', 'utf8'), 'slug');

const SIGNATURES = {
  [`${SLUG}_1.0.1_x64-setup.exe.sig`]: 'sig-nsis\n',
  [`${SLUG}_1.0.1_x86_64.AppImage.sig`]: 'sig-appimage\n',
  [`${SLUG}_1.0.1_amd64.deb.sig`]: 'sig-deb\n',
  [`${SLUG}_1.0.1_aarch64.app.tar.gz.sig`]: 'sig-arm\n',
  [`${SLUG}_1.0.1_aarch64.dmg.sig`]: 'sig-dmg\n',
  [`${SLUG}_1.0.1_x64.app.tar.gz.sig`]: 'sig-intel\n',
};
const RELEASE = [
  `${SLUG}_1.0.1_x64-setup.exe`,
  `${SLUG}_1.0.1_x86_64.AppImage`,
  `${SLUG}_1.0.1_amd64.deb`,
  `${SLUG}_1.0.1_aarch64.app.tar.gz`,
  `${SLUG}_1.0.1_aarch64.dmg`,
  `${SLUG}_1.0.1_x64.app.tar.gz`,
  `${SLUG}-1.0.1-windows.exe`,
  ...Object.keys(SIGNATURES),
];

const build = (names, overrides = {}) =>
  manifest({
    names,
    read: (name) => SIGNATURES[name],
    base: 'https://example.org/download/v1.0.1/',
    version: 'v1.0.1',
    notes: '## What changed\n',
    now: new Date('2026-11-09T12:00:00Z'),
    ...overrides,
  });

describe('latest.json', () => {
  it('lists what each system installs with its format, signature and address', () => {
    const { manifest: written, ignored } = build(RELEASE);

    assert.deepEqual(written, {
      version: '1.0.1',
      pub_date: '2026-11-09T12:00:00.000Z',
      notes: '## What changed',
      platforms: {
        'windows-x86_64': {
          format: 'nsis',
          signature: 'sig-nsis',
          url: `https://example.org/download/v1.0.1/${SLUG}_1.0.1_x64-setup.exe`,
        },
        'linux-x86_64': {
          format: 'appimage',
          signature: 'sig-appimage',
          url: `https://example.org/download/v1.0.1/${SLUG}_1.0.1_x86_64.AppImage`,
        },
        'macos-aarch64': {
          format: 'app',
          signature: 'sig-arm',
          url: `https://example.org/download/v1.0.1/${SLUG}_1.0.1_aarch64.app.tar.gz`,
        },
        'macos-x86_64': {
          format: 'app',
          signature: 'sig-intel',
          url: `https://example.org/download/v1.0.1/${SLUG}_1.0.1_x64.app.tar.gz`,
        },
      },
    });
    assert.deepEqual(ignored, [`${SLUG}_1.0.1_amd64.deb`, `${SLUG}_1.0.1_aarch64.dmg`]);
  });

  it('never takes the standalone executable for the installer', () => {
    const { manifest: written } = build(RELEASE);

    assert.doesNotMatch(written.platforms['windows-x86_64'].url, /windows\.exe$/);
  });

  it('refuses a signature without its file', () => {
    assert.throws(() => build(RELEASE.filter((name) => name !== `${SLUG}_1.0.1_amd64.deb`)), /orphan/);
  });

  it('refuses a release without its Windows installer', () => {
    const names = RELEASE.filter((name) => !name.includes('setup'));

    assert.throws(() => build(names), /no Windows/);
  });

  it('warns of each system that is missing but still writes the manifest', () => {
    const names = RELEASE.filter((name) => !/AppImage|app\.tar\.gz/.test(name));

    const { manifest: written, warnings } = build(names);

    assert.equal(warnings.length, 3);
    assert.deepEqual(Object.keys(written.platforms), ['windows-x86_64']);
  });

  it('refuses empty notes', () => {
    assert.throws(() => build(RELEASE, { notes: '  \n' }), /no release notes/);
  });
});
