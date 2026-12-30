import type { OfficeSnapshot } from './office-workspace';
import type { SurfaceState } from './office-types';

export function actions(snapshot: OfficeSnapshot) {
	const { surface, info, readOnly, busy } = snapshot;
	const selection = surface?.selection;
	if (!selection || !surface.selectedText || busy) return null;
	const { anchor, focus } = selection;
	const single = anchor.paragraph === focus.paragraph;
	if (single && anchor.utf8Offset === focus.utf8Offset) return null;
	const edit = !readOnly && !!info?.capabilities.editText;
	const forward = anchor.utf8Offset < focus.utf8Offset;
	const range = { start: forward ? anchor : focus, end: forward ? focus : anchor };
	const paragraph = snapshot.paragraphs.find(p => p.id === anchor.paragraph);
	const states: Record<string, boolean | 'mixed'> = {};
	if (single && edit && info?.capabilities.inlineFormat && paragraph) {
		let offset = 0;
		const encoder = new TextEncoder();
		for (const run of paragraph.runs) {
			const start = offset;
			offset += encoder.encode(run.text).length;
			if (start >= range.end.utf8Offset || offset <= range.start.utf8Offset) continue;
			for (const [key, value] of Object.entries({ bold: run.effectiveBold, italic: run.format.italic })) {
				const active = value ?? 'mixed';
				states[key] = key in states && states[key] !== active ? 'mixed' : active;
			}
		}
	}
	return { edit, range, states };
}

export function place(rects: DOMRect[], width: number, height: number, viewport: DOMRect) {
	const visible = rects.filter(r => r.bottom > viewport.top && r.top < viewport.bottom &&
		r.right > viewport.left && r.left < viewport.right);
	if (!visible.length || width + 12 > viewport.width) return null;
	const top = Math.min(...visible.map(r => r.top));
	const bottom = Math.max(...visible.map(r => r.bottom));
	const edge = visible[0];
	const left = Math.max(viewport.left + 6, Math.min(edge.left, viewport.right - width - 6));
	if (top - height - 6 >= viewport.top) return { left, top: top - height - 6 };
	if (bottom + height + 6 <= viewport.bottom) return { left, top: bottom + 6 };
	return null;
}

export async function copySelection(surface: SurfaceState, clipboard: Pick<Clipboard, 'writeText'>) {
	await clipboard.writeText(surface.selectedText);
}
