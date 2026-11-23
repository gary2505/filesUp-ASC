// 🔍 SEARCH: "language detection" | "cm language mapping" - file extension → CodeMirror 6 language
// Mirrors the old getMonacoLanguage() coverage; returning [] gives plain text.
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json } from '@codemirror/lang-json';
import { markdown } from '@codemirror/lang-markdown';
import { php } from '@codemirror/lang-php';
import { python } from '@codemirror/lang-python';
import { sass } from '@codemirror/lang-sass';
import { sql } from '@codemirror/lang-sql';
import { cpp } from '@codemirror/lang-cpp';
import { java } from '@codemirror/lang-java';
import { rust } from '@codemirror/lang-rust';
import { xml } from '@codemirror/lang-xml';
import { StreamLanguage } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { svelte } from 'codemirror-lang-svelte';
import { kotlin } from '@codemirror/legacy-modes/mode/clike';
import { dockerFile } from '@codemirror/legacy-modes/mode/dockerfile';
import { go } from '@codemirror/legacy-modes/mode/go';
import { powerShell } from '@codemirror/legacy-modes/mode/powershell';
import { properties } from '@codemirror/legacy-modes/mode/properties';
import { ruby } from '@codemirror/legacy-modes/mode/ruby';
import { shell } from '@codemirror/legacy-modes/mode/shell';
import { toml } from '@codemirror/legacy-modes/mode/toml';
import { yaml } from '@codemirror/legacy-modes/mode/yaml';

const legacy = {
	dockerfile: StreamLanguage.define(dockerFile),
	go: StreamLanguage.define(go),
	ini: StreamLanguage.define(properties),
	kotlin: StreamLanguage.define(kotlin),
	powershell: StreamLanguage.define(powerShell),
	ruby: StreamLanguage.define(ruby),
	shell: StreamLanguage.define(shell),
	toml: StreamLanguage.define(toml),
	yaml: StreamLanguage.define(yaml)
};

// CRITICAL for next agent:
// 1) .svelte MUST use the Svelte parser, not html() — HTML mode misses directives and
//    embedded TS/CSS expressions (they would lose the selected palette).
export function languageForExtension(ext: string): Extension[] {
	const e = ext.toLowerCase();
	if (e === 'ts' || e === 'tsx')
		return [javascript({ typescript: true, jsx: e === 'tsx' })];
	if (e === 'js' || e === 'jsx' || e === 'mjs' || e === 'cjs')
		return [javascript({ jsx: e === 'jsx' })];
	if (e === 'json') return [json()];
	if (e === 'svelte') return [svelte()];
	if (e === 'html' || e === 'htm') return [html()];
	if (e === 'css' || e === 'less') return [css()]; // less: best-effort via CSS parser
	if (e === 'scss' || e === 'sass') return [sass({ indented: e === 'sass' })];
	if (e === 'md' || e === 'markdown') return [markdown()];
	if (e === 'xml' || e === 'svg') return [xml()];
	if (e === 'yaml' || e === 'yml') return [legacy.yaml];
	if (e === 'toml') return [legacy.toml];
	if (e === 'ini') return [legacy.ini];
	if (e === 'rs') return [rust()];
	if (e === 'py') return [python()];
	if (e === 'c' || e === 'h' || e === 'cpp' || e === 'cc' || e === 'cxx' || e === 'hpp')
		return [cpp()];
	if (e === 'java') return [java()];
	if (e === 'kt') return [legacy.kotlin];
	if (e === 'go') return [legacy.go];
	if (e === 'rb') return [legacy.ruby];
	if (e === 'php') return [php()];
	if (e === 'sh' || e === 'bash' || e === 'zsh') return [legacy.shell];
	if (e === 'ps1') return [legacy.powershell];
	if (e === 'sql') return [sql()];
	if (e === 'dockerfile') return [legacy.dockerfile];
	return [];
}
