import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { ROOT, check, references, repository, slug } from './architecture-links.mjs';

const HOME = `# Architecture

See [the core](engine.md#the-notes-index) and [a kind](notes/kinds.md).
`;

const ENGINE = `# The core

## The engine and its host

### The notes index

**Closing is not quitting.** The window hides.

\`\`\`sh
# Not a heading
\`\`\`

## A card is two layers, and the click surface is the lower one
`;

const KINDS = `# Kinds of note

[Home](../README.md) · [the index](../engine.md#the-notes-index)

## The five kinds of note
`;

/** A wiki of three pages, and whatever else `more` adds. */
const files = (more = {}) =>
  new Map(
    Object.entries({
      'docs/architecture/README.md': HOME,
      'docs/architecture/engine.md': ENGINE,
      'docs/architecture/notes/kinds.md': KINDS,
      'CONTRIBUTING.md': '# Contributing\n\n## The end-to-end journeys\n',
      ...more,
    }),
  );

describe('architecture links', () => {
  it('finds nothing wrong in a wiki whose references and links resolve', () => {
    const claude = [
      '→ "The notes index", "The five kinds of note".',
      '(→ « The engine and its host »)',
      '`CONTRIBUTING.md` → "The end-to-end journeys"',
    ].join('\n');

    assert.deepEqual(check(files({ 'CLAUDE.md': claude })), []);
  });

  it('lets a name stop where its heading goes on, or name the bold words that open a paragraph', () => {
    const claude = '→ "A card is two layers", "Closing is not quitting", "A card is two layers…"';

    assert.deepEqual(check(files({ 'CLAUDE.md': claude })), []);
  });

  it('refuses a name cut in the middle of its heading', () => {
    const claude = '→ "A card is two"';

    assert.deepEqual(check(files({ 'CLAUDE.md': claude })), ['CLAUDE.md:1: « A card is two » found nowhere']);
  });

  it('reads a name wrapped over two lines of a comment as one', () => {
    const code = '//! the index (→ "The engine and\n//! its host") is filled\n';

    assert.deepEqual(references(code), [{ name: 'The engine and its host', line: 1, file: null }]);
    assert.deepEqual(check(files({ 'crates/a.rs': code })), []);
  });

  it('refuses a name no heading carries, with its file and line', () => {
    const claude = 'One.\n→ "The modal frame"\n';

    assert.deepEqual(check(files({ 'CLAUDE.md': claude })), ['CLAUDE.md:2: « The modal frame » found nowhere']);
  });

  it('refuses a heading found twice, and a name that finds it', () => {
    const twice = '# Elsewhere\n\n## The notes index\n';

    const problems = check(files({ 'docs/architecture/twice.md': twice, 'CLAUDE.md': '→ "The notes index"' }));

    assert.equal(problems.length, 2, problems.join('\n'));
    assert.match(problems[0], /« The notes index » is there 2 times/);
    assert.match(problems[1], /^CLAUDE\.md:1: « The notes index » found 2 times/);
  });

  it('checks every name of a list after one arrow', () => {
    const claude = '→ "The notes index", "Window geometry".';

    assert.deepEqual(check(files({ 'CLAUDE.md': claude })), ['CLAUDE.md:1: « Window geometry » found nowhere']);
  });

  it('reads a name after another file in that file', () => {
    const claude = '`CONTRIBUTING.md` → "The notes index"';

    assert.deepEqual(check(files({ 'CLAUDE.md': claude })), ['CLAUDE.md:1: « The notes index » found nowhere']);
  });

  it('takes neither a string holding an arrow nor a heading in a code block for what it is not', () => {
    const code = 'let arrow = "→"; text(entry, "x");\n';

    assert.deepEqual(references(code), []);
    assert.deepEqual(check(files({ 'CLAUDE.md': '→ "Not a heading"' })), [
      'CLAUDE.md:1: « Not a heading » found nowhere',
    ]);
  });

  it('refuses a link between pages that leads nowhere, or to a heading its page does not have', () => {
    const page = '# Other\n\n[gone](gone.md) · [no such](engine.md#the-gate) · [ok](notes/kinds.md#the-five-kinds-of-note)\n';

    assert.deepEqual(check(files({ 'docs/architecture/other.md': page })), [
      'docs/architecture/other.md:3: the link gone.md leads nowhere',
      'docs/architecture/other.md:3: the link engine.md#the-gate names no heading of docs/architecture/engine.md',
    ]);
  });

  it('refuses a link into the wiki from elsewhere that leads nowhere, and leaves other links alone', () => {
    const readme = '[Architecture](docs/architecture.md) · [Code](crates/) · [Site](https://example.org)\n';

    assert.deepEqual(check(files({ 'README.md': readme })), [
      'README.md:1: the link docs/architecture.md leads nowhere',
    ]);
  });

  it('anchors a heading as GitHub does', () => {
    assert.equal(slug("The JSON visualiser's model"), 'the-json-visualisers-model');
    assert.equal(slug('`{{fields}}` in a snippet'), 'fields-in-a-snippet');
    assert.equal(slug('Backend and events (interface ↔ core)'), 'backend-and-events-interface--core');
  });

  it('finds every reference and link of the repository resolved', () => {
    assert.deepEqual(check(repository(ROOT)), []);
  });
});
