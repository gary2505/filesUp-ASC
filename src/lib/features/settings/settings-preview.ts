// src/lib/stores/settings.preview.ts
import { get, writable } from 'svelte/store';
import { getSetting, setSetting } from '$lib/features/settings/settings';
import { currentTheme } from '$lib/features/settings/settings-store';
import {
	paletteForTheme,
	readSyntaxSettings,
	syntaxSettings,
	type SyntaxColorOverrides
} from '$lib/P3/Preview/codemirror/syntax-colors';

export type DocViewMode = 'normal' | 'single' | 'two';

export type PreviewSettings = {
	limitsMB: { text: number; image: number; video: number; audio: number; pdf: number };
	openExternallyIfBiggerMB: number | null; // e.g. 500 -> auto offer external
	showSaveChangesPreviewDialog: boolean;
	isUserRulesOff: boolean;
	pdf: { openInIframe: boolean; defaultZoom: 'fit' | 'width' | '100' };
	code: {
		useCodeEditor: boolean;
		wordWrap: boolean;
		/** One-time migration marker: legacy persisted wordWrap:false was the silent old
		 *  default; once flipped to the new ON default, deliberate OFF stays sticky. */
		wordWrapMigrated?: boolean;
		syntaxColors: SyntaxColorOverrides;
	};
	markdown: { renderInWorker: boolean };
	// 🔍 SEARCH: "doc view settings" - document view preferences (Normal/Single Page/Two Pages
	// + page zoom) for the text preview pane. `byExt` keeps per-file-type overrides.
	docView: {
		defaultMode: DocViewMode;
		zoom: number;
		byExt: Record<string, { mode?: DocViewMode; zoom?: number }>;
	};
};

// ——— Hard-coded defaults (NEVER depend on localStorage) ———
const DEFAULTS: PreviewSettings = {
	limitsMB: { text: 5, image: 50, video: 200, audio: 200, pdf: 50 },
	openExternallyIfBiggerMB: 500,
	showSaveChangesPreviewDialog: true,
	isUserRulesOff: false,
	pdf: { openInIframe: true, defaultZoom: 'fit' },
	code: { useCodeEditor: true, wordWrap: true, syntaxColors: {} },
	markdown: { renderInWorker: false },
	docView: { defaultMode: 'normal', zoom: 1, byExt: {} }
};

const KEY = 'previewSettings';

// Per-file-type document view overrides — unknown ext entries / shapes are dropped.
function validateDocViewByExt(raw: any): Record<string, { mode?: DocViewMode; zoom?: number }> {
	const out: Record<string, { mode?: DocViewMode; zoom?: number }> = {};
	if (!raw || typeof raw !== 'object') return out;
	for (const [ext, entry] of Object.entries(raw)) {
		if (typeof ext !== 'string' || !ext || ext.length > 12 || !entry || typeof entry !== 'object') continue;
		const validated: { mode?: DocViewMode; zoom?: number } = {};
		if (['normal', 'single', 'two'].includes((entry as any).mode)) validated.mode = (entry as any).mode;
		if (
			typeof (entry as any).zoom === 'number' &&
			(entry as any).zoom >= 0.5 &&
			(entry as any).zoom <= 2
		)
			validated.zoom = (entry as any).zoom;
		if (validated.mode !== undefined || validated.zoom !== undefined) out[ext] = validated;
	}
	return out;
}

// ——— BULLETPROOF validation function ———
function validatePreviewSettings(parsed: any): PreviewSettings {
	try {
		if (!parsed || typeof parsed !== 'object') {
			return { ...DEFAULTS };
		}

		// Deep merge with validation (palette is NOT persisted — it follows the app theme)
		const syntax = readSyntaxSettings({ editorSyntaxColors: parsed.code?.syntaxColors });
		const validatedSettings: PreviewSettings = {
			limitsMB: {
				text:
					typeof parsed.limitsMB?.text === 'number' && parsed.limitsMB.text > 0
						? parsed.limitsMB.text
						: DEFAULTS.limitsMB.text,
				image:
					typeof parsed.limitsMB?.image === 'number' && parsed.limitsMB.image > 0
						? parsed.limitsMB.image
						: DEFAULTS.limitsMB.image,
				video:
					typeof parsed.limitsMB?.video === 'number' && parsed.limitsMB.video > 0
						? parsed.limitsMB.video
						: DEFAULTS.limitsMB.video,
				audio:
					typeof parsed.limitsMB?.audio === 'number' && parsed.limitsMB.audio > 0
						? parsed.limitsMB.audio
						: DEFAULTS.limitsMB.audio,
				pdf:
					typeof parsed.limitsMB?.pdf === 'number' && parsed.limitsMB.pdf > 0
						? parsed.limitsMB.pdf
						: DEFAULTS.limitsMB.pdf
			},
			openExternallyIfBiggerMB:
				(typeof parsed.openExternallyIfBiggerMB === 'number' &&
					parsed.openExternallyIfBiggerMB > 0) ||
				parsed.openExternallyIfBiggerMB === null
					? parsed.openExternallyIfBiggerMB
					: DEFAULTS.openExternallyIfBiggerMB,
			showSaveChangesPreviewDialog:
				typeof parsed.showSaveChangesPreviewDialog === 'boolean'
					? parsed.showSaveChangesPreviewDialog
					: DEFAULTS.showSaveChangesPreviewDialog,
			isUserRulesOff:
				typeof parsed.isUserRulesOff === 'boolean'
					? parsed.isUserRulesOff
					: DEFAULTS.isUserRulesOff,
			pdf: {
				openInIframe:
					typeof parsed.pdf?.openInIframe === 'boolean'
						? parsed.pdf.openInIframe
						: DEFAULTS.pdf.openInIframe,
				defaultZoom: ['fit', 'width', '100'].includes(parsed.pdf?.defaultZoom)
					? parsed.pdf.defaultZoom
					: DEFAULTS.pdf.defaultZoom
			},
			code: {
				// Legacy key was `useMonaco` (Monaco era) — keep reading it so existing
				// persisted settings survive the CodeMirror migration.
				useCodeEditor:
					typeof parsed.code?.useCodeEditor === 'boolean'
						? parsed.code.useCodeEditor
						: typeof parsed.code?.useMonaco === 'boolean'
							? parsed.code.useMonaco
							: DEFAULTS.code.useCodeEditor,
				wordWrap:
					typeof parsed.code?.wordWrap === 'boolean'
						? parsed.code.wordWrap
						: DEFAULTS.code.wordWrap,
				wordWrapMigrated: parsed.code?.wordWrapMigrated === true,
				syntaxColors: syntax.editorSyntaxColors
			},
			markdown: {
				renderInWorker:
					typeof parsed.markdown?.renderInWorker === 'boolean'
						? parsed.markdown.renderInWorker
						: DEFAULTS.markdown.renderInWorker
			},
			docView: {
				defaultMode: ['normal', 'single', 'two'].includes(parsed.docView?.defaultMode)
					? parsed.docView.defaultMode
					: DEFAULTS.docView.defaultMode,
				zoom:
					typeof parsed.docView?.zoom === 'number' &&
					parsed.docView.zoom >= 0.5 &&
					parsed.docView.zoom <= 2
						? parsed.docView.zoom
						: DEFAULTS.docView.zoom,
				byExt: validateDocViewByExt(parsed.docView?.byExt)
			}
		};

		// One-time migration: word wrap is ON by default now (status-bar toggle + Alt+Z).
		// Legacy persisted `false` was the silent old default, not a choice — flip once;
		// after this the marker keeps a deliberately toggled OFF sticky.
		if (!validatedSettings.code.wordWrapMigrated) {
			validatedSettings.code.wordWrap = true;
			validatedSettings.code.wordWrapMigrated = true;
		}

		return validatedSettings;
	} catch (error) {
		console.warn('[PreviewSettings] Failed to validate settings, using hard defaults:', error);
		return { ...DEFAULTS };
	}
}

// ——— BULLETPROOF save function ———
async function savePreviewSettings(settings: PreviewSettings): Promise<void> {
	try {
		// Validate settings before saving
		if (!settings || typeof settings !== 'object') {
			console.warn('[PreviewSettings] Invalid settings, not saving');
			return;
		}

		await setSetting(KEY, settings);
	} catch (error) {
		console.warn('[PreviewSettings] Failed to save settings (non-critical):', error);
		// App continues to work, just loses persistence
	}
}

export const previewSettings = writable<PreviewSettings>({ ...DEFAULTS });

void (async () => {
	try {
		const loaded = await getSetting<PreviewSettings>(KEY, { ...DEFAULTS });
		previewSettings.set(validatePreviewSettings(loaded));
	} catch (error) {
		console.warn('[PreviewSettings] Failed to load from settings.ts, using defaults:', error);
		previewSettings.set({ ...DEFAULTS });
	}
})();

// Single wiring point for live syntax recolor: on load, on every settings change AND on app
// theme change, push palette + overrides into the editor-facing store (cm-theme.ts
// reconfigures in place). The palette itself is derived from the app theme: light theme →
// white bg, dark theme → dark bg — it is never persisted as a user preference.
function pushSyntaxSettings(settings: PreviewSettings) {
	syntaxSettings.set(
		readSyntaxSettings({
			editorSyntaxPalette: paletteForTheme(get(currentTheme)),
			editorSyntaxColors: settings.code.syntaxColors
		})
	);
}

previewSettings.subscribe((settings) => {
	pushSyntaxSettings(settings);
	void savePreviewSettings(settings);
});

// Theme flips recolor open editors live through the same push.
currentTheme.subscribe(() => pushSyntaxSettings(get(previewSettings)));
