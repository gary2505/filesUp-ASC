// 🔍 SEARCH: "editor theme" | "live syntax recolor" | "appearance slot" | "selection colors" - VS Code Dark/Light Modern theme
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { Compartment, type Extension } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import { tags, type Tag } from '@lezer/highlight';
import { get } from 'svelte/store';
import {
	syntaxColors,
	syntaxPresets,
	syntaxSettings,
	type SyntaxColor,
	type SyntaxPalette,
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

/** The editor surface colors of one palette (the same hexes paletteSurface paints):
 *  shared so feature chrome around an editor (Global Search preview) can match it. */
export function cmSurfaceColors(palette: SyntaxPalette): { background: string; foreground: string; border: string } {
	// CRITICAL: Dark Modern uses #1a2026 for both the editor and gutter.
	return palette === 'dark-modern'
		? { background: '#1a2026', foreground: '#cccccc', border: '#2b2b2b' }
		: { background: '#ffffff', foreground: '#3b3b3b', border: '#e5e5e5' };
}

function paletteSurface(dark: boolean): Extension {
	const { background, foreground, border } = cmSurfaceColors(dark ? 'dark-modern' : 'light-modern');
	// Translucent so CodeMirror's .cm-selectionLayer (behind .cm-content) stays visible on the active line.
	const activeLine = 'oklch(var(--bc) / 0.06)';
	const selection = dark ? '#264f78' : '#add6ff';
	// Find-widget non-active match colors (same pale-yellow in both themes); active match uses DaisyUI info (cyan) below.
	// Dark ink on the pale-yellow bg so matches stay readable in dark theme (light theme already uses this as foreground).
	const match = dark ? '#faeb9c' : '#ffe770aa';
	const matchText = dark ? '#3b3b3b' : foreground;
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
			// '&.cm-editor' (0,3,0+) outranks @codemirror/view & @codemirror/search &light/&dark baseTheme rules.
			'&.cm-editor .cm-activeLine, &.cm-editor .cm-activeLineGutter': { backgroundColor: activeLine },
			'.cm-activeLineGutter': { color: foreground },
			// Double-click / text selection: solid DaisyUI cyan (info); (0,6,0) beats CM baseTheme focused selection.
			'&.cm-editor > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, &.cm-editor.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground':
				{ backgroundColor: 'oklch(var(--in))' },
			'.cm-content ::selection, .cm-content::selection': { backgroundColor: 'oklch(var(--in))' },
			// Selected text ink (cm-selectedText mark from cursorWordHighlighter): info-content, like the
			// active search match — the dark-theme foreground and syntax colors are low-contrast on solid cyan.
			'&.cm-editor .cm-selectedText, &.cm-editor .cm-selectedText *': { color: 'oklch(var(--inc))' },
			// Other occurrences of the selected text (CM highlightSelectionMatches): light 70% cyan instead of
			// CM's stock green. Inside a find match the pale-yellow search match keeps showing (ties the
			// (0,3,0) CM rule above, so the transparency is restated at (0,4,0)).
			'&.cm-editor .cm-selectionMatch': { backgroundColor: 'oklch(var(--in) / 0.7)' },
			'&.cm-editor .cm-searchMatch .cm-selectionMatch': { backgroundColor: 'transparent' },
			'.cm-cursor': { borderLeftColor: foreground },
			// Current-match ROW band (cm-search.ts): subtle DaisyUI base-300 tint behind the match mark.
			'&.cm-editor .cm-line.cm-searchMatchLine': {
				backgroundColor: 'oklch(var(--b3) / 0.55)'
			},
			// Find-in-Selection scope boundary: subtle tint distinct from search matches.
			'&.cm-editor .cm-searchScope': {
				backgroundColor: 'oklch(var(--p) / 0.14)'
			},
			'&.cm-editor .cm-searchMatch': { backgroundColor: match, color: matchText },
			// Active searched word: solid DaisyUI info (cyan) bg + info-content text above the active row.
			'&.cm-editor .cm-searchMatch.cm-searchMatch-selected': {
				position: 'relative',
				zIndex: '2',
				backgroundColor: 'oklch(var(--in))',
				color: 'oklch(var(--inc))',
				outline: '1px solid oklch(var(--in))',
				borderRadius: '2px'
			},
			'&.cm-editor .cm-searchMatch.cm-searchMatch-selected *': {
				color: 'oklch(var(--inc))'
			},
			// Focused single-click caret-on-word highlight: soft selection bg so focus + cursor stand out
			// while keeping normal caret placement intact.
			'&.cm-editor.cm-focused .cm-cursorWord': {
				backgroundColor: selection,
				borderRadius: '2px'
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

const cursorWordMark = Decoration.mark({ class: 'cm-cursorWord' });
const selectedTextMark = Decoration.mark({ class: 'cm-selectedText' });

// Highlights the word under an empty caret while the editor has focus so the user can
// immediately see where focus + cursor are without altering caret placement or selection.
// A non-empty selection is marked cm-selectedText instead (paletteSurface inks it).
const cursorWordHighlighter = ViewPlugin.fromClass(
	class {
		decorations: DecorationSet;
		constructor(view: EditorView) {
			this.decorations = this.highlight(view);
		}
		update(update: ViewUpdate) {
			if (update.docChanged || update.selectionSet || update.focusChanged) {
				this.decorations = this.highlight(update.view);
			}
		}
		highlight(view: EditorView): DecorationSet {
			const { main, ranges } = view.state.selection;
			// Any non-empty range (main or a secondary cursor) is selected text.
			const selected = ranges.filter((range) => !range.empty);
			if (selected.length) {
				return Decoration.set(
					selected.map((range) => selectedTextMark.range(range.from, range.to)),
					true
				);
			}
			if (!view.hasFocus) return Decoration.none;
			const word = view.state.wordAt(main.head);
			if (!word) return Decoration.none;
			return Decoration.set([cursorWordMark.range(word.from, word.to)]);
		}
	},
	{ decorations: (plugin) => plugin.decorations }
);

export function codeEditorTheme(): Extension {
	return [editorLayout, appearanceSlot.of(editorAppearance(get(syntaxSettings))), liveAppearance, cursorWordHighlighter];
}
