#!/usr/bin/env node
// The architecture wiki (`docs/architecture/`) is read by heading: CLAUDE.md, the skills, the
// guides and the code name a section by an arrow and its heading in quotes, never by a page and a
// line. This check fails when such a name finds no section, or more than one, and when a relative
// link into or between the pages leads nowhere.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, posix } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const WIKI = 'docs/architecture/';

/**
 * Where a reference may stand. Left out: the vendored skills, which are generic; HTML, which quotes
 * the interface's paths; and this check and its test, which quote references to refuse them.
 */
const SCANNED = /\.(md|rs|toml|ya?ml|mjs)$/;
const LEFT_OUT = /^(\.claude\/skills\/(frontend-design|webapp-testing|seo|core-web-vitals|accessibility)\/|scripts\/architecture-links)/;

/** GitHub's anchor for a heading. */
export function slug(text) {
  return text
    .toLowerCase()
    .replace(/[^\p{L}\p{N} _-]/gu, '')
    .replace(/ /g, '-');
}

/** Markdown headings, and the bold lead-ins that open a paragraph, outside code fences. */
export function targets(text) {
  const found = [];
  let fenced = false;
  for (const line of text.split('\n')) {
    if (/^\s*```/.test(line)) {
      fenced = !fenced;
      continue;
    }
    if (fenced) {
      continue;
    }
    const heading = line.match(/^#{1,6} (.+?)\s*$/);
    if (heading) {
      found.push({ name: heading[1], heading: true });
      continue;
    }
    const lead = line.match(/^(?:⚠️ )?\*\*(.+?)\*\*/);
    if (lead) {
      found.push({ name: lead[1].replace(/[.:]$/, ''), heading: false });
    }
  }
  return found;
}

/** A wrapped name reads as one line: the break, its indent and a comment's marker are one space. */
const unwrap = (name) => name.replace(/\s*\n\s*(?:\/\/[/!]?|#)?\s*/g, ' ');

/** A space, then the name in either pair of quotes: `"→"` in a string literal is no reference. */
const QUOTED = /^\s+(?:"([^"]+)"|« ([^»]+?) »)/;

/** Every name after an arrow in `text`, the line it starts on, and the file it is said to be in. */
export function references(text) {
  const found = [];
  for (const arrow of text.matchAll(/→/g)) {
    const before = text.slice(text.lastIndexOf('\n', arrow.index) + 1, arrow.index);
    const file = before.match(/([\w./-]+\.md)`?\)?\s*$/)?.[1] ?? null;
    let rest = text.slice(arrow.index + 1);
    let offset = arrow.index + 1;
    for (let quoted = rest.match(QUOTED); quoted; quoted = rest.match(QUOTED)) {
      const line = text.slice(0, offset + quoted.index).split('\n').length;
      found.push({ name: unwrap(quoted[1] ?? quoted[2]), line, file });
      const after = rest.slice(quoted[0].length);
      const comma = after.match(/^,(?=\s+["«])/);
      if (!comma) {
        break;
      }
      offset += quoted[0].length + comma[0].length;
      rest = after.slice(comma[0].length);
    }
  }
  return found;
}

/** A name stops where its heading goes on: at a comma, a colon, a bracket or a full stop. */
const continues = (target, name) => target.startsWith(name) && /^(?:[,:;.]| \(| —)/.test(target.slice(name.length));

/**
 * The one section `name` finds among `sections` (`{ name, heading, page }`), or why it finds none.
 * A heading is preferred to a bold lead-in, and the whole name to its beginning (`…` marks one cut).
 */
export function resolve(name, sections) {
  const cut = name.replace(/…$/, '');
  const tiers = [
    (section) => section.heading && section.name === cut,
    (section) => !section.heading && section.name === cut,
    (section) => section.heading && continues(section.name, cut),
    (section) => !section.heading && continues(section.name, cut),
  ];
  for (const matches of tiers) {
    const found = sections.filter(matches);
    if (found.length === 1) {
      return { section: found[0] };
    }
    if (found.length > 1) {
      return { problem: `found ${found.length} times (${found.map((section) => section.page).join(', ')})` };
    }
  }
  return { problem: 'found nowhere' };
}

/** Relative links of a Markdown file, with their line; a scheme, an absolute path or a mail are left alone. */
export function links(text) {
  const found = [];
  text.split('\n').forEach((line, index) => {
    for (const link of line.matchAll(/\]\(([^)\s]+)\)/g)) {
      if (!/^(?:[a-z][a-z0-9+.-]*:|\/)/i.test(link[1])) {
        found.push({ target: link[1], line: index + 1 });
      }
    }
  });
  return found;
}

/** Problems in `files` (repository path → text), one line each; none when everything resolves. */
export function check(files) {
  const problems = [];
  const sections = [];
  const headings = new Map();
  for (const [path, text] of files) {
    if (!path.startsWith(WIKI) || !path.endsWith('.md')) {
      continue;
    }
    for (const target of targets(text)) {
      sections.push({ ...target, page: path });
      if (target.heading) {
        headings.set(target.name, [...(headings.get(target.name) ?? []), path]);
      }
    }
  }
  if (sections.length === 0) {
    return [`${WIKI}: no page`];
  }
  for (const [name, pages] of headings) {
    if (pages.length > 1) {
      problems.push(`${pages.join(', ')}: the heading « ${name} » is there ${pages.length} times`);
    }
  }

  for (const [path, text] of files) {
    if (!SCANNED.test(path) || LEFT_OUT.test(path)) {
      continue;
    }
    for (const { name, line, file } of references(text)) {
      const within = file && !posix.normalize(file).startsWith(WIKI) ? elsewhere(file, path, files) : sections;
      if (!within) {
        problems.push(`${path}:${line}: « ${name} » is said to be in ${file}, which is not there`);
        continue;
      }
      const { problem } = resolve(name, within);
      if (problem) {
        problems.push(`${path}:${line}: « ${name} » ${problem}`);
      }
    }
    if (path.endsWith('.md')) {
      problems.push(...brokenLinks(path, text, files));
    }
  }
  return problems;
}

/** The sections of a Markdown file outside the wiki that a reference names before its arrow. */
function elsewhere(file, from, files) {
  const path = [posix.normalize(file), posix.join(posix.dirname(from), file)].find((candidate) =>
    files.has(candidate),
  );
  return path ? targets(files.get(path)).map((target) => ({ ...target, page: path })) : null;
}

/** Links of a wiki page, and links into the wiki from anywhere, that lead nowhere. */
function brokenLinks(path, text, files) {
  const problems = [];
  for (const { target, line } of links(text)) {
    const [file, anchor] = target.split('#');
    const resolved = posix.normalize(file === '' ? path : posix.join(posix.dirname(path), file)).replace(/\/$/, '');
    // From outside, only what points at the wiki, or at the single file it was.
    if (!path.startsWith(WIKI) && !resolved.startsWith(WIKI.slice(0, -1))) {
      continue;
    }
    const page = [resolved, `${resolved}/README.md`].find((candidate) => files.has(candidate));
    if (!page && ![...files.keys()].some((known) => known.startsWith(`${resolved}/`))) {
      problems.push(`${path}:${line}: the link ${target} leads nowhere`);
      continue;
    }
    const headings = page?.endsWith('.md') ? targets(files.get(page)).filter((section) => section.heading) : [];
    if (anchor && !headings.some((section) => slug(section.name) === anchor)) {
      problems.push(`${path}:${line}: the link ${target} names no heading of ${page ?? resolved}`);
    }
  }
  return problems;
}

/**
 * Every file of the repository at `root` that git does not ignore, written or not yet added, by
 * path: the text of those a reference or a link may stand in.
 */
export function repository(root) {
  const listed = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard'], {
    cwd: root,
    encoding: 'utf8',
  }).split('\0');
  const files = new Map();
  for (const path of listed.filter(Boolean)) {
    const read = SCANNED.test(path) && existsSync(join(root, path));
    files.set(path, read ? readFileSync(join(root, path), 'utf8') : '');
  }
  return files;
}

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const problems = check(repository(ROOT));
  for (const problem of problems) {
    console.error(`::error::${problem}`);
  }
  process.exit(problems.length ? 1 : 0);
}
