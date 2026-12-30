// gs-oracle.mjs — ground-truth oracle for Global Search tests (mirrors search.rs semantics).
// Usage: node .ai/gs-oracle.mjs --q "text" [--kind file|folder|both] [--cs] [--ww] [--mode contains|starts|ends]
//   [--regex] [--maxMb 1] [--withinH 24] [--inc "*.ts,a,b"] [--exc "*.json,node_modules/"] [--sub 0] [--limit 1000]
import fs from 'node:fs';
import path from 'node:path';

const ROOT = 'D:/filesUp/src/lib';
const a = process.argv.slice(2);
const arg = (n, d) => { const i = a.indexOf('--' + n); return i >= 0 ? a[i + 1] : d; };
const flag = (n) => a.includes('--' + n);

const q = arg('q', null);
const kind = arg('kind', 'both');
const cs = flag('cs');
const ww = flag('ww');
const mode = arg('mode', 'contains');
const useRegex = flag('regex') || mode !== 'contains';
const maxMb = arg('maxMb', null);
const withinH = arg('withinH', null);
const inc = (arg('inc', '') || '').split(',').filter(Boolean);
const exc = (arg('exc', '') || '').split(',').filter(Boolean);
const sub = arg('sub', '1') === '1';
const limit = parseInt(arg('limit', '1000'), 10);

const escRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
let pat = q;
if (mode === 'starts') pat = '\\b' + escRe(q) + '\\w*';
else if (mode === 'ends') pat = '\\w*' + escRe(q) + '\\b';
else if (!useRegex) pat = escRe(q);
let src = useRegex && mode === 'contains' ? q : pat;
if (ww) src = '\\b(?:' + src + ')\\b';
const re = new RegExp(src, (cs ? '' : 'i') + 'g');

function globSrc(g) {
  let s = '', i = 0;
  while (i < g.length) {
    const c = g[i];
    if (c === '*') { if (g[i + 1] === '*') { s += '.*'; i += 2; if (g[i] === '/') i++; } else { s += '[^/]*'; i++; } }
    else if (c === '?') { s += '[^/]'; i++; }
    else if (c === '{') { let d = 1, j = i + 1, inner = ''; while (j < g.length && d) { if (g[j] === '{') d++; else if (g[j] === '}') { d--; if (!d) break; } inner += g[j]; j++; } s += '(' + inner.split(',').map(globSrc).join('|') + ')'; i = j + 1; }
    else if (c === '[') { let j = g.indexOf(']', i + 1); if (j < 0) { s += '\\['; i++; continue; } let cls = g.slice(i + 1, j); if (cls.startsWith('!')) cls = '^' + cls.slice(1); s += '[' + cls + ']'; i = j + 1; }
    else { s += c.replace(/[.+^$()|[\]\\]/g, '\\$&'); i++; }
  }
  return s;
}
const globRe = (g) => new RegExp('^(?:' + globSrc(g) + ')$', 'i');
const hasMeta = (g) => /[*?[{]/.test(g);
const incSet = inc.map(globRe);
const exAll = [], exF = [], exD = [];
for (const g of exc) {
  if (g.endsWith('/')) exD.push(globRe(g.slice(0, -1)));
  else if (hasMeta(g)) exF.push(globRe(g));
  else exAll.push(globRe(g));
}
const dots = false, hidden = false; // defaults: includeDotFolders/includeHidden off
const cutoff = withinH ? Date.now() - parseFloat(withinH) * 3600e3 : null;
const maxBytes = maxMb != null ? Math.max(256, Math.floor(parseFloat(maxMb) * 1048576)) : Infinity;

const mAny = (set, name, rel) => set.some((r) => r.test(name) || r.test(rel));
const dirAllowed = (name, rel) => {
  if (name.startsWith('.') && !dots) return false;
  if (mAny(exAll, name, rel) || exD.some((r) => r.test(name) || r.test(rel))) return false;
  return true;
};
const entryAllowed = (name, rel, isDir) => {
  if (name.startsWith('.') && !dots) return false;
  const ks = isDir ? exD : exF;
  if (mAny(exAll, name, rel) || mAny(ks, name, rel)) return false;
  if (incSet.length && !mAny(incSet, name, rel)) return false;
  return true;
};
const recent = (e) => (e.dir || !cutoff || e.mtime >= cutoff);

const entries = [];
(function walk(d, rel) {
  let ls;
  try { ls = fs.readdirSync(d, { withFileTypes: true }); } catch { return; }
  for (const de of ls) {
    const name = de.name, r = rel ? rel + '/' + name : name;
    const full = d + '/' + name;
    const isDir = de.isDirectory();
    if (isDir) {
      if (sub && dirAllowed(name, r)) walk(full, r);
      continue;
    }
    let st;
    try { st = fs.statSync(full); } catch { continue; }
    const e = { rel: r, name, dir: false, size: st.size, mtime: Math.round(st.mtimeMs) };
    if (sub || r === name) entries.push(e);
  }
})(ROOT, '');

if (q === null) { // name-listing mode (all entries incl dirs)
  const all = [];
  (function walk2(d, rel) {
    let ls;
    try { ls = fs.readdirSync(d, { withFileTypes: true }); } catch { return; }
    for (const de of ls) {
      const name = de.name, r = rel ? rel + '/' + name : name;
      const full = d + '/' + name;
      const isDir = de.isDirectory();
      if (isDir) {
        if (sub && dirAllowed(name, r)) { all.push({ rel: r, name, dir: 1 }); walk2(full, r); }
        continue;
      }
      let st;
      try { st = fs.statSync(full); } catch { continue; }
      all.push({ rel: r, name, dir: 0, size: st.size, mtime: Math.round(st.mtimeMs) });
    }
  })(ROOT, '');
  const out = [];
  let trunc = false;
  for (const e of all) {
    const isDir = !!e.dir;
    if (isDir ? !(kind === 'folder' || kind === 'both') : !(kind === 'file' || kind === 'both')) continue;
    const hay = cs ? e.name : e.name.toLowerCase();
    if (!hay.includes(q ?? '')) continue;
    if (!entryAllowed(e.name, e.rel, isDir)) continue;
    if (!recent(e)) continue;
    out.push(e);
    if (out.length >= limit) { trunc = true; break; }
  }
  console.log(JSON.stringify({ entries: out.length, truncated: trunc }));
  process.exit(0);
}

if (kind !== 'both' && q !== null && flag('names')) {
  // name substring search over files+dirs
  const all = [];
  (function walk3(d, rel) {
    let ls;
    try { ls = fs.readdirSync(d, { withFileTypes: true }); } catch { return; }
    for (const de of ls) {
      const name = de.name, r = rel ? rel + '/' + name : name;
      const isDir = de.isDirectory();
      if (isDir) { if (sub && dirAllowed(name, r)) { all.push({ rel: r, name, dir: 1 }); walk3(d + '/' + name, r); } continue; }
      all.push({ rel: r, name, dir: 0 });
    }
  })(ROOT, '');
  const needle = cs ? q : q.toLowerCase();
  const out = [];
  let trunc = false;
  for (const e of all) {
    const isDir = !!e.dir;
    if (isDir ? !(kind === 'folder' || kind === 'both') : !(kind === 'file' || kind === 'both')) continue;
    const hay = cs ? e.name : e.name.toLowerCase();
    if (!hay.includes(needle)) continue;
    if (!entryAllowed(e.name, e.rel, isDir)) continue;
    if (!recent(e)) continue;
    out.push(e);
    if (out.length >= limit) { trunc = true; break; }
  }
  console.log(JSON.stringify({ entries: out.length, truncated: trunc }));
  process.exit(0);
}

// text search
let files = 0, filesWM = 0, total = 0, skipSize = 0, skipBin = 0, trunc = false;
for (const e of entries) {
  if (!entryAllowed(e.name, e.rel, false)) continue;
  if (!recent(e)) continue;
  if (e.size > maxBytes) { skipSize++; continue; }
  let buf;
  try { buf = fs.readFileSync(ROOT + '/' + e.rel); } catch { continue; }
  const sniff = buf.subarray(0, Math.min(buf.length, 8192));
  if (sniff.includes(0)) { skipBin++; continue; }
  files++;
  const text = buf.toString('utf8');
  const lines = text.split('\n');
  let c = 0;
  for (let li = 0; li < lines.length && !trunc; li++) {
    let line = lines[li];
    if (line.endsWith('\r')) line = line.slice(0, -1);
    re.lastIndex = 0;
    let m;
    while ((m = re.exec(line))) {
      if (total + c >= limit) { trunc = true; break; }
      c++;
      if (!m[0].length) re.lastIndex++;
    }
  }
  if (c) { filesWM++; total += c; }
}
console.log(JSON.stringify({ files, filesWM, total, skipSize, skipBin, truncated: trunc, limit }));
