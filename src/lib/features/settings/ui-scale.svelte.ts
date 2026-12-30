import { onWindow } from '$lib/shared/eventRegistry';
import { isTauriContext } from '$lib/shared/platform';
import { globalIsMac } from '$lib/stores/platform-store';
import {
	listenUiScale,
	readUiScale,
	writeUiScale,
	type ScaleRequest,
	type ScaleShortcut,
	type ScaleSnapshot
} from '$lib/tauri/ui-scale';
import values from './ui-scale-values.json';

const PREVIEW_KEY = 'filesup.preview.uiScalePercent';
const state = $state({ percent: values.default, failed: false });
export const uiScale: Readonly<typeof state> = state;
export const scaleOptions = values.presets.map((percent) => ({
	value: String(percent),
	label: `${percent}%`
}));

let revision = -1;
let queue = Promise.resolve();

function isValid(percent: number): boolean {
	return percent >= values.min && percent <= values.max;
}

export function parseScaleInput(draft: string): number | null {
	const text = draft.trim();
	const percent = Number(text);
	return /^\d+(?:\.\d+)?$/.test(text) && isValid(percent) ? percent : null;
}

function accept(snapshot: ScaleSnapshot) {
	if (snapshot.revision < revision || !isValid(snapshot.percent)) return;
	revision = snapshot.revision;
	state.percent = snapshot.percent;
	state.failed = false;
}

function applyPreview(percent: number) {
	document.documentElement.style.zoom = String(percent / 100);
	accept({ percent, revision: revision + 1 });
}

function nextPreviewScale(request: ScaleRequest): number {
	if (request.action === 'set') return request.percent;
	if (request.action === 'reset') return values.default;
	const delta = request.action === 'in' ? values.step : -values.step;
	return Math.min(values.max, Math.max(values.min, state.percent + delta));
}

export function changeUiScale(request: ScaleRequest): Promise<boolean> {
	const run = queue.then(async () => {
		if (request.action === 'set' && !isValid(request.percent)) return false;
		try {
			if (isTauriContext()) {
				accept(await writeUiScale(request));
			} else {
				const percent = nextPreviewScale(request);
				applyPreview(percent);
				try {
					localStorage.setItem(PREVIEW_KEY, String(percent));
				} catch {
					/* session-only preview */
				}
			}
			return true;
		} catch {
			state.failed = true;
			return false;
		}
	});
	queue = run.then(() => {});
	return run;
}

function shortcut(event: KeyboardEvent): ScaleShortcut | null {
	if (event.isComposing || event.altKey || !(event.ctrlKey || (globalIsMac() && event.metaKey)))
		return null;
	const { key, code, shiftKey } = event;
	if ((!shiftKey && (key === '0' || code === 'Digit0')) || code === 'Numpad0') return 'reset';
	if (key === '=' || key === '+' || code === 'Equal' || code === 'NumpadAdd') return 'in';
	if (!shiftKey && (key === '-' || code === 'Minus' || code === 'NumpadSubtract')) return 'out';
	return null;
}

export function initializeUiScale(): () => void {
	const removeKeys = onWindow(
		'keydown',
		(event: KeyboardEvent) => {
			const action = shortcut(event);
			if (!action) return;
			event.preventDefault();
			event.stopImmediatePropagation();
			if (!event.repeat) void changeUiScale({ action });
		},
		{ ns: 'app.ui-scale', capture: true, passive: false, singleton: false }
	);

	let active = true;
	let removeListener: (() => void) | undefined;
	if (isTauriContext()) {
		queue = queue.then(async () => {
			try {
				const unlisten = await listenUiScale(accept);
				if (active) removeListener = unlisten;
				else unlisten();
			} catch (error) {
				console.warn('[ui-scale] Could not subscribe to scale updates', error);
			}
			if (!active) return;
			try {
				const snapshot = await readUiScale();
				if (active) accept(snapshot);
			} catch {
				if (active) state.failed = true;
			}
		});
	} else {
		let percent = values.default;
		try {
			percent = parseScaleInput(localStorage.getItem(PREVIEW_KEY) ?? '') ?? percent;
		} catch {
			/* default */
		}
		applyPreview(percent);
	}

	return () => {
		active = false;
		removeKeys();
		removeListener?.();
	};
}
