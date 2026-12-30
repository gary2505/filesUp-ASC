// gs-stub.js — browser mock of the FilesUP Tauri bridge for Global Search UI testing.
// Mirrors src-tauri/src/commands/search.rs semantics (2026-12-09). Test fixture only.
(() => {
	const VER = 10;
	if (window.__GS_VER__ === VER) return 'already';
	window.__GS_VER__ = VER;
	window.__GS_STUB__ = true;
	const enc = new TextEncoder();
	const ROOT_FW = 'D:/filesUp/src/lib';
	const ROOT = 'D:\\filesUp\\src\\lib';
	let MAN = null;
	const contentCache = new Map();
	const ignoreStore = {};
	window.__GS_CALLS = [];
	window.__GS_ERRS = [];
	window.__GS_FETCH_ERRS = [];
	let cbId = 0, lid = 0;
	const cbs = {};

	async function man() {
		if (MAN) return MAN;
		MAN = await (await fetch('/gs-manifest.json')).json();
		return MAN;
	}
	function normRoot(r) {
		return r.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
	}
	function validRoot(r) { return normRoot(r) === ROOT.toLowerCase(); }

	// ---- globset-ish glob -> RegExp (case-insensitive like Rust build_set) ----
	function globSrc(g) {
		let s = '', i = 0;
		while (i < g.length) {
			const c = g[i];
			if (c === '*') {
				if (g[i + 1] === '*') { s += '.*'; i += 2; if (g[i] === '/') i++; }
				else { s += '[^/]*'; i++; }
			} else if (c === '?') { s += '[^/]'; i++; }
			else if (c === '{') {
				let depth = 1, j = i + 1, inner = '';
				while (j < g.length && depth) {
					if (g[j] === '{') depth++;
					else if (g[j] === '}') { depth--; if (!depth) break; }
					inner += g[j]; j++;
				}
				s += '(' + inner.split(',').map(globSrc).join('|') + ')';
				i = j + 1;
			} else if (c === '[') {
				let j = g.indexOf(']', i + 1);
				if (j < 0) { s += '\\['; i++; continue; }
				let cls = g.slice(i + 1, j);
				if (cls.startsWith('!')) cls = '^' + cls.slice(1);
				s += '[' + cls + ']';
				i = j + 1;
			} else { s += c.replace(/[.+^$()|[\]\\]/g, '\\$&'); i++; }
		}
		return s;
	}
	function globRe(g) { return new RegExp('^(?:' + globSrc(g) + ')$', 'i'); }
	function hasMeta(g) { return /[*?[{]/.test(g); }

	function buildFilter(f) {
		f = f || {};
		const inc = (f.includeGlobs || []).map(globRe);
		const exAll = [], exF = [], exD = [];
		for (const g of (f.excludeGlobs || [])) {
			if (g.endsWith('/')) exD.push(globRe(g.slice(0, -1)));
			else if (hasMeta(g)) exF.push(globRe(g));
			else exAll.push(globRe(g));
		}
		const hrs = f.modifiedWithinHours;
		const after = (hrs != null && isFinite(hrs) && hrs > 0)
			? Date.now() - Math.min(hrs, 36500) * 3600e3 : null;
		return {
			inc, exAll, exF, exD,
			hasInc: inc.length > 0,
			after,
			dots: !!f.includeDotFolders,
			sub: f.includeSubfolders !== false
		};
	}
	function vis(name, ft) { return !(name.startsWith('.') && !ft.dots); } // OS hidden attr mocked false
	function mAny(set, name, rel) { return set.some((re) => re.test(name) || re.test(rel)); }
	function dirAllowed(name, rel, ft) {
		if (!vis(name, ft)) return false;
		if (mAny(ft.exAll, name, rel) || ft.exD.some((re) => re.test(name) || re.test(rel))) return false;
		return true;
	}
	function entryAllowed(name, rel, isDir, ft) {
		if (!vis(name, ft)) return false;
		const kind = isDir ? ft.exD : ft.exF;
		if (mAny(ft.exAll, name, rel) || mAny(kind, name, rel)) return false;
		if (ft.hasInc && !mAny(ft.inc, name, rel)) return false;
		return true;
	}
	function recent(e, ft) { return e.dir || !ft.after || e.mtime >= ft.after; }
	// Rust prunes traversal at dir_allowed; anything under a pruned dir is never visited.
	function underPrunedDir(rel, ft) {
		const parts = rel.split('/');
		for (let i = 1; i < parts.length; i++) {
			if (!dirAllowed(parts[i - 1], parts.slice(0, i).join('/'), ft)) return true;
		}
		return false;
	}
	function winPath(rel) { return ROOT + '\\' + rel.split('/').join('\\'); }
	function relFromPath(p) {
		if (typeof p !== 'string') return null;
		const norm = p.replace(/\//g, '\\').toLowerCase();
		if (!norm.startsWith(ROOT.toLowerCase() + '\\')) return null;
		return norm.slice(ROOT.length + 1).split('\\').join('/');
	}

	async function searchNames(a) {
		const M = await man();
		if (!validRoot(a.root)) throw new Error('Path is not a directory');
		const ft = buildFilter(a.filters);
		const cs = !!a.caseSensitive;
		const needle = cs ? a.pattern : a.pattern.toLowerCase();
		const mk = a.matchKind || 'both';
		const limit = a.limit || 1000;
		const out = []; let trunc = false, scanned = 0;
		for (const e of M.entries) {
			if (!ft.sub && e.rel.includes('/')) continue;
			scanned++;
			const isDir = !!e.dir;
			if (underPrunedDir(e.rel, ft)) continue;
			if (isDir ? !(mk === 'folder' || mk === 'both') : !(mk === 'file' || mk === 'both')) continue;
			const hay = cs ? e.name : e.name.toLowerCase();
			if (!hay.includes(needle)) continue;
			if (!entryAllowed(e.name, e.rel, isDir, ft)) continue;
			if (!recent(e, ft)) continue;
			out.push({ path: winPath(e.rel), name: e.name, kind: isDir ? 'folder' : 'file', size: isDir ? null : e.size, mtime: isDir ? null : e.mtime });
			if (out.length >= limit) { trunc = true; break; }
		}
		return { entries: out, truncated: trunc, scanned };
	}

	function escRe(s) { return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); }
	function buildRe(pattern, cs, ww, useRe) {
		let src = useRe ? pattern : escRe(pattern);
		if (ww) src = '\\b(?:' + src + ')\\b';
		return new RegExp(src, (cs ? '' : 'i') + 'g');
	}
	function parseRawModule(js) {
		const i = js.indexOf('export default');
		if (i < 0) return null;
		let s = js.slice(i + 'export default'.length).trim();
		if (s.endsWith(';')) s = s.slice(0, -1);
		return JSON.parse(s);
	}
	async function fetchRaw(url) {
		for (let k = 0; k < 4; k++) {
			try {
				const r = await fetch(url);
				if (!r.ok) throw new Error('HTTP ' + r.status);
				return await r.text();
			} catch (e) {
				if (k === 3) throw e;
				await new Promise((res) => setTimeout(res, 150 * (k + 1)));
			}
		}
	}
	let CONTENT = null;
	async function contentAll() {
		if (CONTENT) return CONTENT;
		CONTENT = await (await fetch('/gs-content.json')).json();
		return CONTENT;
	}
	async function contentOf(rel) {
		const C = await contentAll();
		const t = C[rel];
		if (typeof t !== 'string') return { err: 1 };
		return { text: t };
	}
	function clearErrCache() {
		for (const [k, v] of contentCache) if (v && v.err) contentCache.delete(k);
	}
	async function searchText(a) {
		clearErrCache();
		const M = await man();
		if (!validRoot(a.root)) throw new Error('Path is not a directory');
		const ft = buildFilter(a.filters);
		let re;
		try { re = buildRe(a.pattern, !!a.caseSensitive, !!a.wholeWord, !!a.useRegex); }
		catch (e) { throw new Error('Invalid search pattern: ' + (e.message || e)); }
		if (!a.pattern) throw new Error('Empty search pattern');
		const mb = a.filters ? a.filters.maxFileSizeMb : null;
		const maxBytes = (a.maxFileBytes != null) ? a.maxFileBytes
			: (mb != null ? Math.max(256, Math.floor(mb * 1048576)) : Infinity);
		const limit = a.limit || 2000;
		const matches = [];
		let filesRead = 0, fwm = 0, skipSize = 0, skipBin = 0, trunc = false, scanned = 0;
		for (const e of M.entries) {
			if (!ft.sub && e.rel.includes('/')) continue;
			scanned++;
			if (e.dir) continue;
			if (underPrunedDir(e.rel, ft)) continue;
			if (!entryAllowed(e.name, e.rel, false, ft)) continue;
			if (!recent(e, ft)) continue;
			if (e.size > maxBytes) { skipSize++; continue; }
			const c = await contentOf(e.rel);
			if (c.err) continue;
			if (c.text === null || c.text.indexOf('\u0000') >= 0 && c.text.indexOf('\u0000') < 8192) { skipBin++; continue; }
			filesRead++;
			const lines = c.text.split('\n');
			let has = false;
			for (let li = 0; li < lines.length && !trunc; li++) {
				let line = lines[li];
				if (line.endsWith('\r')) line = line.slice(0, -1);
				re.lastIndex = 0;
				let m;
				while ((m = re.exec(line))) {
					has = true;
					matches.push({
						path: winPath(e.rel),
						lineNumber: li + 1,
						byteOffset: enc.encode(line.slice(0, m.index)).length,
						byteLen: enc.encode(m[0]).length,
						lineText: line
					});
					if (m[0].length === 0) re.lastIndex++;
					if (matches.length >= limit) { trunc = true; break; }
				}
			}
			if (has) fwm++;
		}
		return { matches, truncated: trunc, filesRead, filesWithMatches: fwm, filesSkippedSize: skipSize, filesSkippedBinary: skipBin, scanned };
	}

	async function hasSub(a) {
		if (!validRoot(a.root)) return false;
		const M = await man();
		return M.entries.some((e) => e.dir);
	}

	async function searchStats(a, by) {
		const M = await man();
		if (!validRoot(a.root)) throw new Error('Path is not a directory');
		const ft = buildFilter(a.filters);
		const n = a.topN || 50;
		let es = M.entries.filter((e) => !e.dir && (ft.sub || !e.rel.includes('/')) && !underPrunedDir(e.rel, ft) && entryAllowed(e.name, e.rel, false, ft)
			&& (!a.minBytes || e.size >= a.minBytes));
		if (by === 'size') es.sort((x, y) => y.size - x.size);
		else es.sort((x, y) => (y.mtime || 0) - (x.mtime || 0));
		return {
			entries: es.slice(0, n).map((e) => ({ path: winPath(e.rel), name: e.name, size: e.size, mtime: e.mtime })),
			truncated: false, scanned: M.entries.length
		};
	}

	async function ignoreRead(a) {
		const key = normRoot(a.root) + '|' + a.file;
		const st = ignoreStore[key];
		if (st) return { status: 'ok', content: st.content, stamp: st.stamp, invalidPatterns: [], error: null };
		try {
			const url = '/@fs/' + a.root.split('\\').join('/') + '/' + a.file + '?raw';
			const t = parseRawModule(await (await fetch(url)).text());
			if (t !== null) return { status: 'ok', content: t, stamp: 'r' + Date.now(), invalidPatterns: [], error: null };
		} catch (e) { /* missing */ }
		return { status: 'missing', content: '', stamp: 'm' + Date.now(), invalidPatterns: [], error: null };
	}
	function ignoreWrite(a) {
		const key = normRoot(a.root) + '|' + a.file;
		const stamp = 'w' + Date.now();
		ignoreStore[key] = { content: a.contents, stamp };
		return { status: 'saved', stamp, message: null };
	}
		// Simplified gitignore-style matcher: last match wins, '!' negation, trailing '/' dirs only,
		// pattern without '/' matches the basename, leading '/' anchors to root.
	function ignoreExplain(a) {
		const parse = (text, src) => (text == null ? [] : text.split('\n').map((l) => l.trim()).filter(Boolean).map((l) => {
			let neg = false, dirOnly = false;
			if (l.startsWith('!')) { neg = true; l = l.slice(1); }
			if (l.endsWith('/')) { dirOnly = true; l = l.slice(0, -1); }
			const anchored = l.startsWith('/');
			if (anchored) l = l.slice(1);
			const body = anchored ? globSrc(l) : '(?:.*/)?' + globSrc(l);
			return { re: new RegExp('^(?:' + body + ')$', 'i'), neg, dirOnly, line: l, src };
		}));
		const rules = [...parse(a.rules.searchIgnore, '.search-ignore'), ...parse(a.rules.ignore, '.ignore')];
		return (a.items || []).map((it) => {
			let res = { ignored: false, rule: null, source: null, via: null };
			for (const r of rules) {
				if (r.dirOnly && !it.isDir) continue;
				if (r.re.test(it.path)) {
					res = { ignored: !r.neg, rule: (r.neg ? '!' : '') + r.line, source: r.src, via: null };
				}
			}
			// via: an excluded ancestor
			if (res.ignored && it.path.includes('/')) {
				const parts = it.path.split('/');
				for (let i = 1; i < parts.length; i++) {
					const anc = parts.slice(0, i).join('/');
					const ancEx = rules.filter((r) => !r.neg && (!r.dirOnly || true) && r.re.test(anc));
					if (ancEx.length) { res.via = anc; break; }
				}
			}
			return res;
		});
	}
	async function listDir(a) {
		const p = normRoot(a.path);
		if (!p.startsWith(ROOT.toLowerCase())) return [];
		const rel = p.slice(ROOT.length).replace(/^\\+/, '');
		const M = await man();
		const prefix = rel ? rel + '\\' : '';
		const seen = new Set();
		const out = [];
		for (const e of M.entries) {
			if (!e.rel.startsWith(prefix)) continue;
			const rest = e.rel.slice(prefix.length);
			if (rest.includes('/')) continue;
			if (seen.has(rest)) continue;
			seen.add(rest);
			out.push({
				id: e.rel, path: winPath(e.rel), name: e.name,
				kind: e.dir ? 'folder' : 'file', is_directory: !!e.dir,
				size: e.dir ? undefined : e.size, mtime: e.dir ? undefined : e.mtime,
				ext: e.dir ? undefined : e.name.split('.').pop()
			});
		}
		return out;
	}

	window.__TAURI_INTERNALS__ = {
		metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
		transformCallback: (cb) => { const id = ++cbId; cbs[id] = cb; return id; },
		unregisterCallback: (id) => { delete cbs[id]; },
		convertFileSrc: (p, proto) => (proto || 'asset') + '://localhost/' + encodeURIComponent(p),
		invoke: async (cmd, args = {}) => {
			const rec = { cmd, args, res: null };
			window.__GS_CALLS.push(rec);
			try {
				let r;
				switch (cmd) {
					case 'plugin:event|listen': return ++lid;
					case 'plugin:event|unlisten': return null;
					case 'cancel_operation': return null;
					case 'plugin:window|is_maximized': return false;
					case 'search_names': r = await searchNames(args); break;
					case 'search_text': r = await searchText(args); break;
					case 'search_has_subfolders': r = await hasSub(args); break;
					case 'search_largest': r = await searchStats(args, 'size'); break;
					case 'search_recent': r = await searchStats(args, 'mtime'); break;
					case 'search_ignore_read': r = await ignoreRead(args); break;
					case 'search_ignore_write': r = ignoreWrite(args); break;
					case 'search_ignore_explain': r = ignoreExplain(args); break;
					case 'list_dir': r = await listDir(args); break;
					case 'get_file_info': {
						const rel = relFromPath(args.path);
						if (rel == null) return { size: 0 };
						const t = (await contentAll())[rel];
						return { size: typeof t === 'string' ? enc.encode(t).length : 0 };
					}
					case 'read_text_file': {
						const rel = relFromPath(args.path);
						return rel != null ? ((await contentAll())[rel] ?? '') : '';
					}
					case 'read_text_slice': {
						const rel = relFromPath(args.path);
						const t = rel != null ? ((await contentAll())[rel] ?? '') : '';
						return t.slice(0, args.maxBytes ?? 65536);
					}
					default: return null;
				}
				rec.res = (r && r.entries) ? { n: r.entries.length, trunc: r.truncated, scanned: r.scanned }
					: (r && r.matches) ? { n: r.matches.length, files: r.filesWithMatches, read: r.filesRead, skipSize: r.filesSkippedSize, skipBin: r.filesSkippedBinary, trunc: r.truncated, scanned: r.scanned }
					: r;
				window.__GS_LAST = { cmd, args, res: rec.res };
				return r;
			} catch (e) {
				rec.err = String(e && e.message || e);
				window.__GS_ERRS.push(cmd + ': ' + rec.err);
				throw e;
			}
		}
	};
	return 'installed';
})();
