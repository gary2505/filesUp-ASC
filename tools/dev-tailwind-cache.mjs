import { createHash, randomUUID } from 'node:crypto';
import disk from 'node:fs';
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import postcss from 'postcss';
import loadConfig from 'tailwindcss/loadConfig.js';

const rootDir = fileURLToPath(new URL('../', import.meta.url));
const stylesheet = path.resolve(rootDir, 'src/lib/app/app.css');
const tailwindConfig = path.resolve(rootDir, 'tailwind.config.ts');
const cacheFile = path.resolve(rootDir, 'node_modules/.cache/filesup-tailwind.json');
const fixedInputs = [
	tailwindConfig,
	path.resolve(rootDir, 'postcss.config.js'),
	path.resolve(rootDir, 'package.json'),
	path.resolve(rootDir, 'pnpm-lock.yaml'),
	fileURLToPath(import.meta.url)
];

function globFiles(patterns, cwd) {
	return disk.globSync(patterns, { cwd, followSymlinks: true }).map((file) => path.resolve(cwd, file));
}

function snapshot(source, patterns, sourceMaps) {
	const files = new Set([...globFiles(patterns, rootDir), ...fixedInputs]);
	const hash = createHash('sha256');
	hash.update(JSON.stringify([stylesheet, process.cwd(), process.version, process.env.NODE_ENV, sourceMaps, source]));
	// Finish the cache check together rather than queuing reads behind Vite's startup transforms.
	for (const file of [...files].sort()) {
		const contents = disk.readFileSync(file);
		hash.update(JSON.stringify([file, contents.length]));
		hash.update(contents);
	}
	return { key: hash.digest('hex'), files };
}

function tracksAllDependencies(messages, files) {
	const directories = new Map();
	for (const message of messages) {
		if (message.type === 'dependency') {
			const file = path.resolve(message.file);
			if (file !== stylesheet && !files.has(file)) return false;
		} else if (message.type === 'dir-dependency') {
			const patterns = directories.get(message.dir) ?? [];
			patterns.push(message.glob);
			directories.set(message.dir, patterns);
		} else {
			return false;
		}
	}
	for (const [directory, patterns] of directories) {
		if (globFiles(patterns, directory).some((file) => !files.has(file))) return false;
	}
	return true;
}

function readCache(snapshot, from, upstream) {
	try {
		const cached = JSON.parse(disk.readFileSync(cacheFile, 'utf8'));
		if (cached.key === snapshot.key && typeof cached.css === 'string' && Array.isArray(cached.messages)
			&& tracksAllDependencies([...upstream, ...cached.messages], snapshot.files)) {
			return {
				root: postcss.parse(cached.css, { from, map: cached.map ? { prev: cached.map } : false }),
				messages: cached.messages
			};
		}
	} catch {
		// A missing or unreadable cache is the same as a cold compile.
	}
}

async function writeCache(entry) {
	const temporary = `${cacheFile}.${randomUUID()}.tmp`;
	await fs.mkdir(path.dirname(cacheFile), { recursive: true });
	try {
		await fs.writeFile(temporary, JSON.stringify(entry), { flag: 'wx' });
		await fs.rename(temporary, cacheFile);
	} finally {
		await fs.rm(temporary, { force: true }).catch(() => {});
	}
}

function prepareCache(root, sourceMaps) {
	try {
		const patterns = loadConfig(tailwindConfig).content;
		if (!Array.isArray(patterns) || patterns.some((glob) => typeof glob !== 'string' || glob.startsWith('!'))) return;
		const source = root.toString();
		return { patterns, source, before: snapshot(source, patterns, sourceMaps) };
	} catch {
		// A workspace that cannot be read can still use the normal Tailwind compiler.
	}
}

function debugCache(status, started) {
	if (process.env.FILESUP_CSS_CACHE_DEBUG) {
		console.info(`[FilesUP CSS] cache ${status} in ${Math.round(performance.now() - started)} ms`);
	}
}

export function devTailwindCache(tailwind) {
	let firstGlobalTransform = true;
	return {
		postcssPlugin: 'filesup-dev-tailwind-cache',
		async Once(root, { result }) {
			const { from, map } = result.opts;
			const sourceMaps = Boolean(map);
			const started = performance.now();
			const useCache = firstGlobalTransform && from && path.resolve(from) === stylesheet && disk.globSync;
			// Future transforms use Tailwind's live context, including after a cache hit.
			if (useCache) firstGlobalTransform = false;
			const inputs = useCache ? prepareCache(root, sourceMaps) : undefined;
			const upstream = [...result.messages];
			const cached = inputs && readCache(inputs.before, from, upstream);
			if (cached) {
				root.removeAll();
				// Appending a Root through PostCSS normalizes its leading whitespace.
				root.nodes = cached.root.nodes;
				for (const node of root.nodes) node.parent = root;
				root.raws = cached.root.raws;
				root.source = cached.root.source;
				result.messages.push(...cached.messages);
				debugCache('hit', started);
				return;
			}

			const compiled = await postcss([
				(_root, nested) => nested.messages.push(...upstream),
				tailwind
			]).process(root, {
				...result.opts,
				to: from,
				map: inputs && sourceMaps ? { inline: false, annotation: false, sourcesContent: true } : false
			});
			const messages = compiled.messages.slice(upstream.length);
			result.messages.push(...messages);
			if (inputs) {
				debugCache('miss', started);
				try {
					const after = snapshot(inputs.source, inputs.patterns, sourceMaps);
					if (after.key === inputs.before.key && tracksAllDependencies([...upstream, ...messages], after.files)) {
						await writeCache({ key: after.key, messages, css: compiled.css, map: compiled.map?.toJSON() });
					}
				} catch {
					// Keep serving the compiled stylesheet if the cache can't be written.
				}
			}
		}
	};
}
