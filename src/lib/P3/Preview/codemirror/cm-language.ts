import { StreamLanguage } from '@codemirror/language';
import type { Compartment, Extension } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';

// Keep each parser behind a dynamic import so opening an editor loads only the
// grammar for the current file. Svelte needs its own parser for directives and embeds.
const loadJavaScript = (ext: string) =>
	import('@codemirror/lang-javascript').then(({ javascript }) =>
		javascript({ typescript: ext === 'ts' || ext === 'tsx', jsx: ext === 'jsx' || ext === 'tsx' })
	);
const loadHtml = () => import('@codemirror/lang-html').then(({ html }) => html());
const loadCss = () => import('@codemirror/lang-css').then(({ css }) => css());
const loadSass = (ext: string) =>
	import('@codemirror/lang-sass').then(({ sass }) => sass({ indented: ext === 'sass' }));
const loadMarkdown = () => import('@codemirror/lang-markdown').then(({ markdown }) => markdown());
const loadXml = () => import('@codemirror/lang-xml').then(({ xml }) => xml());
const loadYaml = () =>
	import('@codemirror/legacy-modes/mode/yaml').then(({ yaml }) => StreamLanguage.define(yaml));
const loadCpp = () => import('@codemirror/lang-cpp').then(({ cpp }) => cpp());
const loadShell = () =>
	import('@codemirror/legacy-modes/mode/shell').then(({ shell }) => StreamLanguage.define(shell));

const loaders: Partial<Record<string, (extension: string) => Promise<Extension>>> = {
	ts: loadJavaScript,
	tsx: loadJavaScript,
	js: loadJavaScript,
	jsx: loadJavaScript,
	mjs: loadJavaScript,
	cjs: loadJavaScript,
	json: () => import('@codemirror/lang-json').then(({ json }) => json()),
	svelte: () => import('codemirror-lang-svelte').then(({ svelte }) => svelte()),
	html: loadHtml,
	htm: loadHtml,
	css: loadCss,
	less: loadCss,
	scss: loadSass,
	sass: loadSass,
	md: loadMarkdown,
	markdown: loadMarkdown,
	xml: loadXml,
	svg: loadXml,
	yaml: loadYaml,
	yml: loadYaml,
	toml: () =>
		import('@codemirror/legacy-modes/mode/toml').then(({ toml }) => StreamLanguage.define(toml)),
	ini: () =>
		import('@codemirror/legacy-modes/mode/properties').then(({ properties }) =>
			StreamLanguage.define(properties)
		),
	rs: () => import('@codemirror/lang-rust').then(({ rust }) => rust()),
	py: () => import('@codemirror/lang-python').then(({ python }) => python()),
	c: loadCpp,
	h: loadCpp,
	cpp: loadCpp,
	cc: loadCpp,
	cxx: loadCpp,
	hpp: loadCpp,
	java: () => import('@codemirror/lang-java').then(({ java }) => java()),
	kt: () =>
		import('@codemirror/legacy-modes/mode/clike').then(({ kotlin }) =>
			StreamLanguage.define(kotlin)
		),
	go: () => import('@codemirror/legacy-modes/mode/go').then(({ go }) => StreamLanguage.define(go)),
	rb: () =>
		import('@codemirror/legacy-modes/mode/ruby').then(({ ruby }) => StreamLanguage.define(ruby)),
	php: () => import('@codemirror/lang-php').then(({ php }) => php()),
	sh: loadShell,
	bash: loadShell,
	zsh: loadShell,
	ps1: () =>
		import('@codemirror/legacy-modes/mode/powershell').then(({ powerShell }) =>
			StreamLanguage.define(powerShell)
		),
	sql: () => import('@codemirror/lang-sql').then(({ sql }) => sql()),
	dockerfile: () =>
		import('@codemirror/legacy-modes/mode/dockerfile').then(({ dockerFile }) =>
			StreamLanguage.define(dockerFile)
		)
};

const languages = new Map<string, Promise<Extension>>();

export function configureEditorLanguage(
	view: EditorView,
	compartment: Compartment,
	extension: string
) {
	view.dispatch({ effects: compartment.reconfigure([]) });
	const key = extension.toLowerCase();
	const load = Object.prototype.hasOwnProperty.call(loaders, key) ? loaders[key] : undefined;
	if (!load) return;

	let pending = languages.get(key);
	if (!pending) {
		pending = load(key).catch((error: unknown) => {
			languages.delete(key);
			console.warn('Could not load editor syntax highlighting', error);
			return [];
		});
		languages.set(key, pending);
	}

	let current = true;
	void pending.then((language) => {
		if (current) view.dispatch({ effects: compartment.reconfigure(language) });
	});
	return () => {
		current = false;
	};
}
