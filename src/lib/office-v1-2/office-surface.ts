import type { OfficeWorkspace } from './office-workspace';
import type { EditKind, Position, SurfaceState } from './office-types';
import { navigationDirection, keyboardPlatform } from './opendoc/keyboard.mjs';
import { createVerticalGoal } from './opendoc/caret_navigation.mjs';
import { createClickCounter } from './opendoc/unit_selection.mjs';
import { monitorOfficeTyping } from './office-typing-trace'; // T:TYP

export interface OfficeSurfaceOptions {
	workspace: OfficeWorkspace;
	enabled: boolean;
	input: HTMLTextAreaElement;
	onComposition(text: string): void;
	onFocus(focused: boolean): void;
}

// The input proxy/composition lifecycle follows OpenDoc's editor_text_input.
// It never stores document text; positions and edits belong to native OpenDoc.
export function officeSurface(root: HTMLElement, initial: OfficeSurfaceOptions) {
	let options = initial;
	let surface: SurfaceState | null = null;
	let composing = false;
	let suppressComposition = '';
	let dragging = false;
	let pointerId: number | null = null;
	let pendingPoint: { x: number; y: number } | null = null;
	let dragFrame = 0;
	let dragRunning = false;
	let disposed = false;
	const verticalGoal = createVerticalGoal();
	const clickCounter = createClickCounter();
	const unsubscribe = options.workspace.state.subscribe((snapshot) => { surface = snapshot.surface; });
	const modelPosition = (position: Position) => ({ node: position.paragraph, offset: position.utf8Offset });
	const run = (operation: Promise<unknown>) => { void operation.catch(() => {}); };
	const listen = <K extends keyof HTMLElementEventMap>(target: HTMLElement, name: K, listener: (event: HTMLElementEventMap[K]) => void) => {
		target.addEventListener(name, listener);
		return () => target.removeEventListener(name, listener);
	};
	const input = initial.input;
	const stopTypingTrace = monitorOfficeTyping(input, initial.workspace.path); // T:TYP

	function focusInput() {
		if (!disposed && options.enabled) input.focus({ preventScroll: true });
	}
	function pageAt(x: number, y: number): HTMLElement | null {
		const pages = Array.from(root.querySelectorAll<HTMLElement>('[data-office-page]'));
		return pages.find((page) => {
			const box = page.getBoundingClientRect();
			return x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
		}) ?? (dragging ? pages.reduce<HTMLElement | null>((nearest, page) => {
			if (!nearest) return page;
			const distance = (element: HTMLElement) => {
				const box = element.getBoundingClientRect();
				return Math.max(box.top - y, 0, y - box.bottom) + Math.max(box.left - x, 0, x - box.right);
			};
			return distance(page) < distance(nearest) ? page : nearest;
		}, null) : null);
	}
	function hit(x: number, y: number, extend: boolean, clicks = 1): Promise<SurfaceState | null> {
		const page = pageAt(x, y);
		if (!page) return Promise.resolve(null);
		const box = page.getBoundingClientRect();
		verticalGoal.clear();
		return options.workspace.interact({
			type: 'hit-test', page: Number(page.dataset.officePage),
			x: (x - box.left) * Number(page.dataset.widthPoints) / box.width,
			y: (y - box.top) * Number(page.dataset.heightPoints) / box.height,
			extend, clicks
		});
	}
	async function dragPoint() {
		dragFrame = 0;
		if (dragRunning) return;
		const point = pendingPoint;
		pendingPoint = null;
		if (!point || disposed || !options.enabled) return;
		dragRunning = true;
		const viewport = root.querySelector('[id^=office-page-scroll]');
		if (viewport instanceof HTMLElement) {
			const box = viewport.getBoundingClientRect();
			const delta = point.y < box.top + 28 ? -24 : point.y > box.bottom - 28 ? 24 : 0;
			if (delta && dragging) {
				const previous = viewport.scrollTop;
				viewport.scrollBy({ top: delta });
				if (viewport.scrollTop !== previous) pendingPoint = point;
			}
		}
		try { await hit(point.x, point.y, true); } catch { /* Workspace displays the error. */ }
		finally { dragRunning = false; }
		if (pendingPoint && !disposed) dragFrame = requestAnimationFrame(() => { void dragPoint(); });
	}
	function pointerDown(event: PointerEvent) {
		if (event.button !== 0 || composing || (event.target instanceof Element && event.target.closest('button'))) return;
		if (!options.enabled) { root.focus({ preventScroll: true }); return; }
		if (!pageAt(event.clientX, event.clientY)) return;
		event.preventDefault();
		event.stopPropagation();
		dragging = true;
		pointerId = event.pointerId;
		root.setPointerCapture(event.pointerId);
		const clicks = clickCounter.press(event.clientX, event.clientY, event.timeStamp);
		run(hit(event.clientX, event.clientY, event.shiftKey, clicks));
		focusInput();
	}
	function pointerMove(event: PointerEvent) {
		if (!dragging || pointerId !== event.pointerId) return;
		pendingPoint = { x: event.clientX, y: event.clientY };
		if (!dragFrame && !dragRunning) dragFrame = requestAnimationFrame(() => { void dragPoint(); });
	}
	function pointerUp(event: PointerEvent) {
		if (pointerId !== event.pointerId) return;
		if (pendingPoint && event.type !== 'pointercancel') run(hit(pendingPoint.x, pendingPoint.y, true));
		pendingPoint = null;
		cancelAnimationFrame(dragFrame); dragFrame = 0;
		if (root.hasPointerCapture(event.pointerId)) root.releasePointerCapture(event.pointerId);
		dragging = false;
		pointerId = null;
		focusInput();
	}
	function insert(text: string, kind: EditKind = 'typing') {
		verticalGoal.clear();
		run(options.workspace.editText(text, kind));
	}
	function beforeInput(event: InputEvent) {
		if (!options.enabled || composing || event.isComposing) return;
		if (event.inputType === 'insertText' || event.inputType === 'insertReplacementText' || event.inputType === 'insertFromComposition') {
			event.preventDefault();
			const text = event.data ?? '';
			if (suppressComposition && text === suppressComposition) { suppressComposition = ''; return; }
			suppressComposition = '';
			if (text) insert(text);
		} else if (event.inputType === 'insertParagraph' || event.inputType === 'insertLineBreak') {
			event.preventDefault(); insert('\n', event.inputType === 'insertLineBreak' ? 'line-break' : 'paragraph');
		} else if (event.inputType.startsWith('delete')) {
			event.preventDefault();
			run(options.workspace.deleteText(event.inputType.includes('Forward') ? 'right' : 'left'));
		} else if (event.inputType === 'historyUndo' || event.inputType === 'historyRedo') {
			event.preventDefault(); run(options.workspace.history(event.inputType === 'historyUndo' ? 'undo' : 'redo'));
		}
	}
	function keydown(event: KeyboardEvent) {
		if (!options.enabled) return;
		// Let the host's window handler implement Ctrl+S.
		if (event.key === 'F7' || ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's')) return;
		event.stopPropagation();
		if (composing || event.isComposing || event.keyCode === 229) return;
		suppressComposition = '';
		const modifier = keyboardPlatform() === 'apple' ? event.metaKey : event.ctrlKey;
		if (modifier && event.key.toLowerCase() === 'a') {
			event.preventDefault(); run(options.workspace.interact({ type: 'select-all' })); return;
		}
		if (modifier && (event.key.toLowerCase() === 'z' || event.key.toLowerCase() === 'y')) {
			event.preventDefault(); verticalGoal.clear();
			run(options.workspace.history(event.key.toLowerCase() === 'y' || event.shiftKey ? 'redo' : 'undo')); return;
		}
		const direction = navigationDirection(event);
		if (direction) {
			event.preventDefault();
			const focus = surface?.selection?.focus;
			const goalX = focus ? verticalGoal.columnFor(direction, modelPosition(focus), () => surface?.caret?.x ?? null) : null;
			run(options.workspace.interact({ type: 'move', direction, extend: event.shiftKey, goalX }).then((next) => {
				if (next.selection) verticalGoal.keep(next.goalX, modelPosition(next.selection.focus));
			})); return;
		}
		if (event.key === 'Backspace' || event.key === 'Delete') {
			event.preventDefault(); verticalGoal.clear();
			const backward = event.key === 'Backspace';
			const word = keyboardPlatform() === 'apple' ? event.altKey : event.ctrlKey;
			run(options.workspace.deleteText(backward ? word ? 'wordLeft' : 'left' : word ? 'wordRight' : 'right')); return;
		}
		if (event.key === 'Enter') { event.preventDefault(); insert('\n', event.shiftKey ? 'line-break' : 'paragraph'); }
		if (event.key === 'Tab') { event.preventDefault(); insert('\t'); }
	}
	const cleanups = [
		listen(root, 'pointerdown', pointerDown), listen(root, 'pointermove', pointerMove),
		listen(root, 'pointerup', pointerUp), listen(root, 'pointercancel', pointerUp),
		listen(input, 'keydown', keydown), listen(input, 'beforeinput', beforeInput),
		listen(input, 'input', () => { if (!composing) input.value = ''; }),
		listen(input, 'focus', () => options.onFocus(true)),
		listen(input, 'blur', () => options.onFocus(false)),
		listen(input, 'compositionstart', () => { composing = true; suppressComposition = ''; options.onComposition(''); }),
		listen(input, 'compositionupdate', (event) => options.onComposition(event.data)),
		listen(input, 'compositionend', (event) => {
			composing = false; options.onComposition(''); input.value = '';
			if (options.enabled && event.data) { suppressComposition = event.data; insert(event.data, 'composition'); }
		}),
		listen(input, 'paste', (event) => {
			if (!options.enabled || composing) return;
			event.preventDefault(); event.stopPropagation();
			const text = event.clipboardData?.getData('text/plain');
			if (text) insert(text, 'paste');
		}),
		listen(input, 'copy', (event) => {
			if (!surface?.selectedText) return;
			event.preventDefault(); event.stopPropagation(); event.clipboardData?.setData('text/plain', surface.selectedText);
		}),
		listen(input, 'cut', (event) => {
			if (!options.enabled || !surface?.selectedText || !event.clipboardData) return;
			event.preventDefault(); event.stopPropagation();
			event.clipboardData.setData('text/plain', surface.selectedText);
			run(options.workspace.editText('', 'delete', surface.selection ?? undefined));
		})
	];
	if (options.enabled) run(options.workspace.interact({ type: 'selection', selection: null }));
	return {
		update(next: OfficeSurfaceOptions) {
			const enabled = options.enabled;
			options = next;
			if (!enabled && next.enabled) run(options.workspace.interact({ type: 'selection', selection: null }));
			if (enabled && !next.enabled) {
				composing = false; suppressComposition = ''; input.value = '';
				dragging = false; pointerId = null; pendingPoint = null;
				cancelAnimationFrame(dragFrame); dragFrame = 0;
				input.blur(); options.onComposition('');
			}
		},
		destroy() {
			stopTypingTrace(); // T:TYP
			disposed = true; cancelAnimationFrame(dragFrame);
			unsubscribe(); cleanups.forEach((cleanup) => cleanup());
		}
	};
}
