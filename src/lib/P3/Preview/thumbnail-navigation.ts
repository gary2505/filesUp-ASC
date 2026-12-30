export function thumbnailNavigation(node: HTMLElement, current: boolean) {
	function reveal(active: boolean) {
		if (!active) return;
		const focused = document.activeElement;
		if (focused?.matches('[data-page-thumbnail]') && node.closest('[data-sections-panel]')?.contains(focused)) {
			node.focus({ preventScroll: true });
		}
		node.scrollIntoView({ block: 'nearest' });
	}

	function focusTile() {
		node.focus({ preventScroll: true });
	}

	function navigate(event: KeyboardEvent) {
		if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
		if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
		event.preventDefault();
		event.stopPropagation();

		const rail = node.closest('[data-sections-panel]');
		if (!rail) return;
		const tiles = Array.from(rail.querySelectorAll<HTMLElement>('[data-page-thumbnail]'));
		const next = tiles[tiles.indexOf(node) + (event.key === 'ArrowDown' ? 1 : -1)];
		if (!next) return;
		next.focus({ preventScroll: true });
		next.scrollIntoView({ block: 'nearest' });
		next.click();
	}

	node.addEventListener('click', focusTile);
	node.addEventListener('keydown', navigate);
	reveal(current);
	return {
		update: reveal,
		destroy() {
			node.removeEventListener('click', focusTile);
			node.removeEventListener('keydown', navigate);
		}
	};
}
