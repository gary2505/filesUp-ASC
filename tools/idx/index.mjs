import fs from 'node:fs';
import path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { updateUiIndex, isUiSource, UI_INDEX_VERSION, UI_INDEX_PURPOSE } from './ui-index-source.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const sourceRoots = ['src', 'src-tauri/src', 'crash-reporting', 'extensions', 'office-v1-2', 'scripts', 'tools'];

const uiIndexPath = path.join(root, '.ai/idx/ui-idx.json');
const ignoredDirectories = new Set([
  '.git', '.ai', 'node_modules', 'target', 'dist', 'build', 'coverage', '.codex', '.aws', '.ssh', '.pnpm-store', 'vendor'
]);
const digest = bytes => createHash('sha256').update(bytes).digest('hex');

function snapshot(previousHashes = {}, accepts = isUiSource) {
  const sourceHashes = Object.create(null);
  const sources = [];
  function visit(directory) {
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      const full = path.join(directory, entry.name);
      const file = path.relative(root, full).split(path.sep).join('/');
      if (/^(?:\.env(?:\.(?!(?:example|sample|template)$).*)?|secrets(?:\..*)?|credentials(?:\.json)?|id_(?:rsa|ed25519)|\.gnupg)$/i.test(entry.name)) continue;
      if (ignoredDirectories.has(entry.name) || file === 'src/rust-analyzer') continue;
      if (entry.isDirectory()) visit(full);
      else if (entry.isFile() && accepts(file)) {
        const bytes = fs.readFileSync(full);
        sourceHashes[file] = digest(bytes);
        if (sourceHashes[file] === previousHashes[file]) continue;
        try { sources.push({ path: file, text: new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes) }); }
        catch { sources.push({ path: file, text: '', warning: 'UI_SOURCE_ENCODING' }); }
      }
    }
  }
  for (const sourceRoot of sourceRoots) {
    const directory = path.join(root, sourceRoot);
    if (fs.existsSync(directory)) visit(directory);
  }
  return { sourceHashes, sources };
}

function sameSources(a, b) {
  return a && typeof a === 'object' && !Array.isArray(a) &&
    Object.keys(a).length === Object.keys(b).length && Object.keys(b).every(file => a[file] === b[file]);
}

function validEntry(entry, sourceHashes) {
  return entry && Object.hasOwn(sourceHashes, entry.file) && Number.isSafeInteger(entry.line) && entry.line > 0 &&
    ['id', 'label', 'tooltip'].every(field => entry[field] === null || typeof entry[field] === 'string') &&
    Array.isArray(entry.aliases) && entry.aliases.every(alias => typeof alias === 'string') &&
    typeof entry.tag === 'string' && ['static', 'unresolved'].includes(entry.resolution);
}

// CRITICAL for future agents: verify the complete inventory and source bytes
// before returning cached locations so moved files and shifted lines stay current.
export async function ensureUiIndex({ force = false } = {}) {
  let saved;
  const originalBytes = readIndexBytes(uiIndexPath);
  try { if (originalBytes !== undefined) saved = JSON.parse(originalBytes); }
  catch (error) { if (!(error instanceof SyntaxError)) throw error; }
  const reusable = !force && saved?.version === UI_INDEX_VERSION && saved.sourceHashes && saved.records &&
    sameSources(saved.sourceHashes, Object.fromEntries(Object.keys(saved.records).map(file => [file, saved.sourceHashes[file]]))) &&
    Array.isArray(saved.entries) && saved.entries.every(entry => validEntry(entry, saved.sourceHashes)) &&
    Array.isArray(saved.warnings) && saved.warnings.every(warning => typeof warning?.file === 'string' && typeof warning.reason === 'string');
  const { sourceHashes, sources } = snapshot(reusable ? saved.sourceHashes : undefined);
  if (reusable && sameSources(saved.sourceHashes, sourceHashes)) {
    const status = saved.warnings.length ? 'complete_with_warnings' : 'complete';
    if (saved.status === status && saved.purpose === UI_INDEX_PURPOSE) return saved;
    if (saved.status === 'building' && saved.buildToken) return saved;
    if (readIndexBytes(uiIndexPath) !== originalBytes) throw new Error('UI index changed during indexing. Retry the command.');
    const { version, entries, warnings, records } = saved;
    return publishUiIndex({ version, entries, warnings, records, sourceHashes });
  }
  const cachedRecords = reusable ? Object.fromEntries(Object.entries(saved.records).map(([file, record]) =>
    [file, Object.hasOwn(sourceHashes, file) ? record : null])) : {};
  const { entries, warnings, updatedRecords } = await updateUiIndex(sources, cachedRecords, reusable ? saved.entries : []);
  if (!sameSources(snapshot(sourceHashes).sourceHashes, sourceHashes)) throw new Error('UI source changed during indexing. Retry the command.');
  const records = Object.fromEntries(Object.entries({ ...cachedRecords, ...updatedRecords }).filter(([, record]) => record !== null));
  if (readIndexBytes(uiIndexPath) !== originalBytes) throw new Error('UI index changed during indexing. Retry the command.');
  return publishUiIndex({ version: UI_INDEX_VERSION, entries, sourceHashes, warnings, records });
}

function readIndexBytes(file) {
  try { return fs.readFileSync(file, 'utf8'); }
  catch (error) { if (error.code === 'ENOENT') return undefined; throw error; }
}

function publishUiIndex(contents) {
  return publishIndex(uiIndexPath, UI_INDEX_PURPOSE, contents);
}

function publishIndex(destination, purpose, contents) {
  const data = { status: contents.warnings.length ? 'complete_with_warnings' : 'complete', purpose, updatedAt: Date.now(), ...contents };
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  const pending = destination + '.' + randomUUID() + '.tmp';
  try {
    fs.writeFileSync(pending, JSON.stringify(data, null, 2).replace(/^\{\n/, '{') + '\n', { flag: 'wx' });
    fs.renameSync(pending, destination);
  } finally {
    fs.rmSync(pending, { force: true });
  }
  return data;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    await ensureUiIndex();
    await writeProjectIndexes();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

export async function writeProjectIndexes() {
  const { extractProjectIndex, isProjectIndexSource, PROJECT_INDEX_PURPOSE, PROJECT_INDEX_VERSION } =
    await import('./project-index-source.mjs');
  const outDir = path.join(root, '.ai/idx');
  const projectPath = path.join(outDir, 'project-idx.json');
  const originalBytes = readIndexBytes(projectPath);
  const { sources, sourceHashes } = snapshot(undefined, isProjectIndexSource);
  sources.sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  const result = await extractProjectIndex(sources);
  if (!sameSources(snapshot(sourceHashes, isProjectIndexSource).sourceHashes, sourceHashes)) {
    throw new Error('Project source changed during indexing. Retry the command.');
  }
  const { localization, ...project } = result;
  if (readIndexBytes(projectPath) !== originalBytes) throw new Error('Project index changed during indexing. Retry the command.');
  publishIndex(projectPath, PROJECT_INDEX_PURPOSE,
    { version: PROJECT_INDEX_VERSION, sourceHashes, ...project });
  publishIndex(path.join(outDir, 'i18n-idx.json'), 'Find UI copy and translation keys by English text.',
    { version: PROJECT_INDEX_VERSION, scannedFiles: project.scannedFiles, warnings: project.warnings, ...localization });
}
