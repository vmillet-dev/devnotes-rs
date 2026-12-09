// Copies Prettier into crates/text/prettier: the formatter the application runs in QuickJS
// (`text::format`, plan D1). `node scripts/prettier.mjs` after raising the version here.
import { execSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const VERSION = '3.9.10';
const TO = join('crates', 'text', 'prettier');
const PLUGINS = [
  'angular',
  'babel',
  'estree',
  'graphql',
  'html',
  'markdown',
  'postcss',
  'typescript',
  'yaml',
];

// npm checks the archive against the registry's digest; nothing of it is run.
const folder = mkdtempSync(join(tmpdir(), 'prettier-'));
const run = (command) => execSync(command, { cwd: folder, encoding: 'utf8' });
const archive = run(`npm pack prettier@${VERSION} --silent`).trim();
run(`tar -xzf ${archive}`);

const FROM = join(folder, 'package');
rmSync(TO, { recursive: true, force: true });
mkdirSync(TO, { recursive: true });
copyFileSync(join(FROM, 'standalone.js'), join(TO, 'standalone.js'));
for (const plugin of PLUGINS) copyFileSync(join(FROM, 'plugins', `${plugin}.js`), join(TO, `${plugin}.js`));
copyFileSync(join(FROM, 'LICENSE'), join(TO, 'LICENSE'));
rmSync(folder, { recursive: true, force: true });

console.log(`Prettier ${VERSION}: standalone and ${PLUGINS.length} plugins`);
