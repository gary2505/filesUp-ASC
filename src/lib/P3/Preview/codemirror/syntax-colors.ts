// 🔍 SEARCH: "syntax palette" | "syntax color overrides" - VS Code Dark+/Light+ token palettes
// Svelte store consumed by cm-theme.ts (live recolor) and PreviewSettings.svelte (dialog).
// Persistence lives in settings-preview.ts (previewSettings.code) — that store pushes into
// `syntaxSettings` on load and on every change; this module itself never touches storage.
import { writable } from 'svelte/store';

export type SyntaxPalette = 'dark-modern' | 'light-modern';

// Modern inherits its token colors from VS Code's Dark+ and Light+ themes.
export const syntaxPresets = {
	'dark-modern': {
		keyword: '#569cd6',
		control: '#c586c0',
		string: '#ce9178',
		comment: '#6a9955',
		number: '#b5cea8',
		type: '#4ec9b0',
		function: '#dcdcaa',
		variable: '#9cdcfe',
		property: '#9cdcfe',
		tag: '#569cd6',
		attribute: '#9cdcfe',
		punctuation: '#808080'
	},
	'light-modern': {
		keyword: '#0000ff',
		control: '#af00db',
		string: '#a31515',
		comment: '#008000',
		number: '#098658',
		type: '#267f99',
		function: '#795e26',
		variable: '#001080',
		property: '#001080',
		tag: '#800000',
		attribute: '#e50000',
		punctuation: '#800000'
	}
} satisfies Record<SyntaxPalette, Record<string, string>>;

export type SyntaxColor = keyof typeof syntaxPresets['dark-modern'];
export type SyntaxColorOverrides = Partial<Record<SyntaxColor, string>>;
export const syntaxColors = Object.keys(syntaxPresets['dark-modern']) as SyntaxColor[];

export type SyntaxSettings = {
	editorSyntaxPalette: SyntaxPalette;
	editorSyntaxColors: SyntaxColorOverrides;
};

export const defaultSyntaxSettings: SyntaxSettings = {
	// Matches currentTheme's 'light' default; settings-preview.ts re-derives from the app theme.
	editorSyntaxPalette: 'light-modern',
	editorSyntaxColors: {}
};

export const syntaxSettings = writable(defaultSyntaxSettings);

// DaisyUI dark themes from the theme switcher — everything else renders light.
const darkThemes = new Set(['dark', 'synthwave', 'halloween', 'luxury', 'night', 'coffee']);

// The editor palette follows the app theme: light theme → white bg, dark theme → dark bg.
export function paletteForTheme(theme: string): SyntaxPalette {
	return darkThemes.has(theme) ? 'dark-modern' : 'light-modern';
}

// CRITICAL for next agent:
// 1) Only #rrggbb overrides pass validation — anything else is dropped to the preset color.
// 2) Both palettes share ONE override set (switching palette keeps customizations).
export function readSyntaxSettings(settings: {
	editorSyntaxPalette?: unknown;
	editorSyntaxColors?: unknown;
}): SyntaxSettings {
	const editorSyntaxPalette =
		settings.editorSyntaxPalette === 'light-modern' ? 'light-modern' : 'dark-modern';
	const source = settings.editorSyntaxColors;
	const editorSyntaxColors: SyntaxColorOverrides = {};
	if (source && typeof source === 'object' && !Array.isArray(source)) {
		for (const key of syntaxColors) {
			const color = (source as Record<string, unknown>)[key];
			if (typeof color === 'string' && /^#[0-9a-f]{6}$/i.test(color))
				editorSyntaxColors[key] = color.toLowerCase();
		}
	}
	return { editorSyntaxPalette, editorSyntaxColors };
}
