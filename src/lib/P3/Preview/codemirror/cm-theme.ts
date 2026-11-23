// 🔍 SEARCH: "editor theme" | "live syntax recolor" | "appearance slot" - VS Code Dark/Light Modern theme
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { Compartment, type Extension } from '@codemirror/state';
import { EditorView, ViewPlugin } from '@codemirror/view';
import { tags, type Tag } from '@lezer/highlight';
import { get } from 'svelte/store';
import {
	syntaxColors,
	syntaxPresets,
	syntaxSettings,
	type SyntaxColor,
	type SyntaxSettings
} from './syntax-colors';

const syntaxTags: Record<SyntaxColor, Tag[]> = {
	keyword: [tags.keyword, tags.bool, tags.null, tags.atom],
	control: [tags.controlKeyword, tags.processingInstruction, tags.meta],
	string: [tags.string, tags.character, tags.regexp, tags.attributeValue, tags.url, tags.escape, tags.color],
	comment: [tags.comment],
	number: [tags.number, tags.unit],
	type: [tags.typeName, tags.className, tags.namespace],
	function: [tags.function(tags.variableName), tags.function(tags.propertyName), tags.macroName],
	variable: [tags.variableName, tags.name, tags.labelName],
	property: [tags.propertyName],
	tag: [tags.tagName, tags.heading],
	attribute: [tags.attributeName, tags.documentMeta],
	punctuation: [tags.angleBracket, tags.separator, tags.bracket]
};

const editorLayout = EditorView.theme({
	'&': {
		height: '100%',
		minWidth: '0',
		maxWidth: '100%',
		fontSize: '13px'
	},
	'.cm-scroller': {
		fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace'
	}
});

function paletteSurface(dark: boolean): Extension {
	// CRITICAL: Dark Modern uses #1a2026 for both the editor and gutter.
	const background = dark ? '#1a2026' : '#ffffff';
	const foreground = dark ? '#cccccc' : '#3b3b3b';
	const border = dark ? '#2b2b2b' : '#e5e5e5';
	const activeLine = dark ? '#282828' : '#f5f5f5';
	const selection = dark ? '#264f78' : '#add6ff';
	// Find-widget match colors (VS Code Dark+/Light+): muted brown others, amber current.
	const match = dark ? '#62331588' : '#ffe770aa';
	const matchSelected = dark ? '#9e6a03' : '#f8e3a1';
	return EditorView.theme(
		{
			'&': {
				backgroundColor: background,
				color: foreground,
				// Consumed by cm-line-selection.ts — filesUP uses DaisyUI 4 which has no
				// --color-info / --color-base-100 design tokens, so ship fixed palette hexes.
				'--cm-gutter-selected': selection
			},
			'.cm-gutters': { backgroundColor: background, color: '#6e7681', borderRight: `1px solid ${border}` },
			'.cm-activeLine, .cm-activeLineGutter': { backgroundColor: activeLine },
			'.cm-activeLineGutter': { color: foreground },
			'.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground':
				{ backgroundColor: selection },
			'.cm-content ::selection, .cm-content::selection': { backgroundColor: selection },
			'.cm-cursor': { borderLeftColor: foreground },
			'.cm-searchMatch': { backgroundColor: match },
			'.cm-searchMatch-selected': { backgroundColor: matchSelected, outline: `1px solid ${matchSelected}` },
			// Current-match ROW band (cm-search.ts currentMatchLineHighlighter): DaisyUI base
			// tint — base-300 → base-200 (--b3/--b2, DaisyUI 4 naming) with a fixed fallback,
			// same caveat as --cm-gutter-selected above.
			'.cm-searchMatchLine': {
				backgroundColor: `var(--b3, var(--b2, ${dark ? '#2b333b' : '#e2e8f0'}))`
			}
		},
		{ dark }
	);
}

const surfaces = { 'dark-modern': paletteSurface(true), 'light-modern': paletteSurface(false) };

function editorSyntaxHighlight({ editorSyntaxPalette, editorSyntaxColors }: SyntaxSettings) {
	const colors = { ...syntaxPresets[editorSyntaxPalette], ...editorSyntaxColors };
	return HighlightStyle.define(syntaxColors.map((key) => ({ tag: syntaxTags[key], color: colors[key] })));
}

const appearances = new WeakMap<SyntaxSettings, Extension>();

function editorAppearance(settings: SyntaxSettings): Extension {
	let appearance = appearances.get(settings);
	if (!appearance) {
		appearance = [
			surfaces[settings.editorSyntaxPalette],
			syntaxHighlighting(editorSyntaxHighlight(settings))
		];
		appearances.set(settings, appearance);
	}
	return appearance;
}
const appearanceSlot = new Compartment();

// CRITICAL for next agent:
// 1) Replace the active palette in place via Compartment.reconfigure. Rebuilding the editor
//    when colors change would discard open buffers' selection and undo state.
const liveAppearance = ViewPlugin.define((view) => {
	const unsubscribe = syntaxSettings.subscribe((settings) => {
		const extension = editorAppearance(settings);
		if (appearanceSlot.get(view.state) !== extension) {
			view.dispatch({ effects: appearanceSlot.reconfigure(extension) });
		}
	});
	return { destroy: unsubscribe };
});

export function codeEditorTheme(): Extension {
	return [editorLayout, appearanceSlot.of(editorAppearance(get(syntaxSettings))), liveAppearance];
}
