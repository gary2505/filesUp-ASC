import type { ViewMode } from '$lib/folderViews/view.types';
import { createClickController } from '$lib/system/ux-controller/click-controller';

export const viewOptions = [
	{ id: 'gallery', label: 'Gallery', description: 'Clean thumbnails without labels' },
	{ id: 'grid', label: 'Grid', description: 'Thumbnail grid with labels' },
	{ id: 'list', label: 'List', description: 'Compact list with icons' },
	{ id: 'details', label: 'Dets', description: 'Detailed information columns' }
] as const;

const DOUBLE_CLICK_MS = 500;

export function createViewControlClicks({
	isDisabled,
	getMode,
	togglePopup,
	selectView
}: {
	isDisabled: () => boolean;
	getMode: () => ViewMode;
	togglePopup: () => void;
	selectView: (mode: ViewMode) => Promise<void>;
}) {
	function createCycleController(direction: 1 | -1) {
		return createClickController(
			{
				onSingle: (_event, { signal }) => {
					if (!signal.aborted && !isDisabled()) togglePopup();
				},
				onDouble: (_event, { signal }) => {
					if (signal.aborted || isDisabled()) return;
					const mode = getMode();
					const index = viewOptions.findIndex((option) => option.id === mode);
					const next = (index + direction + viewOptions.length) % viewOptions.length;
					return selectView(viewOptions[next].id);
				}
			},
			{
				delayMs: DOUBLE_CLICK_MS,
				doubleClickThresholdMs: direction === -1 ? DOUBLE_CLICK_MS : undefined
			}
		);
	}

	const left = createCycleController(1);
	const right = createCycleController(-1);

	return {
		onClick(event: MouseEvent) {
			if (isDisabled()) return;
			// Keyboard and assistive technology activations open the menu immediately.
			if (event.detail === 0) togglePopup();
			else left.onClick(event);
		},
		onDoubleClick: left.onDoubleClick,
		onAuxClick(event: MouseEvent) {
			if (event.button === 2 && !isDisabled()) right.onClick(event);
		},
		onContextMenu(event: MouseEvent) {
			event.preventDefault();
			event.stopPropagation();
		}
	};
}
