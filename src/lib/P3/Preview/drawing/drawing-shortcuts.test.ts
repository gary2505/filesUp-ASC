// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { handleDrawingShortcut } from './drawing-shortcuts';
import { DrawingController } from './drawing-controller.svelte';
import * as libraryAssetService from './library-assets/library-asset-service';

afterEach(() => {
	vi.restoreAllMocks();
});

function makeController() {
	const controller = new DrawingController();
	controller.setEnabled(true);
	return controller;
}

function makeKeyEvent(key: string, opts: Partial<KeyboardEvent> = {}): KeyboardEvent {
	const ev = {
		key,
		ctrlKey: false,
		metaKey: false,
		shiftKey: false,
		altKey: false,
		target: null,
		preventDefault: vi.fn(),
		stopPropagation: vi.fn(),
		stopImmediatePropagation: vi.fn(),
		...opts
	} as unknown as KeyboardEvent;
	return ev;
}

describe('drawing shortcuts', () => {
	it('maps number key to width presets', () => {
		const controller = makeController();
		controller.setTool('line');

		expect(handleDrawingShortcut(makeKeyEvent('9'), controller)).toBe(true);
		expect(controller.strokeWidth).toBe(24);
	});

	it('routes numeric typing to an active measure preview before generic width presets', () => {
		const controller = new DrawingController();
		controller.setEnabled(true);
		controller.setImageContext('measure-shortcut-preview.png', 100, 100);
		controller.displayW = 100;
		controller.displayH = 100;
		controller.setMeasureSubtool('measure');

		controller.beginDraw({ x: 0.2, y: 0.2 }, { clickCount: 1 });
		controller.commitDraw();

		expect(handleDrawingShortcut(makeKeyEvent('1'), controller)).toBe(true);
		expect(handleDrawingShortcut(makeKeyEvent('0'), controller)).toBe(true);
		expect(controller.strokeWidth).toBe(4);
		expect(controller.draftItem?.type).toBe('measure');
		const draft = controller.draftItem;
		if (!draft || draft.type !== 'measure') throw new Error('Expected active measure draft');
		expect(draft.x2).toBeCloseTo(0.3, 6);
		expect(draft.y2).toBeCloseTo(0.2, 6);

		expect(handleDrawingShortcut(makeKeyEvent('Enter'), controller)).toBe(true);
		expect(controller.isDrawing).toBe(false);
		expect(controller.items).toHaveLength(0);
		expect(controller.lastMeasureReadout?.subtool).toBe('measure');
		expect(controller.lastMeasureReadout?.x2).toBeCloseTo(0.3, 6);
	});

	it('supports redo with Ctrl+Y alias', () => {
		const controller = makeController();
		const redo = vi.spyOn(controller, 'redo');

		expect(handleDrawingShortcut(makeKeyEvent('y', { ctrlKey: true }), controller)).toBe(true);
		expect(redo).toHaveBeenCalledTimes(1);
	});

	it('D activates the Dimension subtool instead of toggling default colors', () => {
		const controller = new DrawingController();
		controller.setEnabled(true);
		controller.setTool('line');
		controller.setStrokeColor('#ff0000');
		controller.setFillColor('#00ff00');
		controller.setWidth(8);

		const handled = handleDrawingShortcut(makeKeyEvent('d'), controller);

		expect(handled).toBe(true);
		expect(controller.activeTool).toBe('tape-measure');
		expect(controller.activeMeasureSubtool).toBe('dimension');
		expect(controller.strokeWidth).toBe(1);
		expect(controller.strokeColor).toBe('#AAAAAA');
		expect(controller.fillColor).toBe('#00ff00');
	});

	it('Escape cancels pending Dimension hint and staged draft', () => {
		const controller = new DrawingController();
		controller.setEnabled(true);
		controller.setImageContext('dimension-escape-cancel.png', 100, 100);
		controller.displayW = 100;
		controller.displayH = 100;
		controller.items = [
			{ id: 'base-line', type: 'line', color: '#111111', width: 2, opacity: 1, createdAt: 1, x1: 0.2, y1: 0.2, x2: 0.8, y2: 0.2 }
		];
		controller.setMeasureSubtool('dimension');

		const invalidStartHandled = handleDrawingShortcut(makeKeyEvent('d'), controller);
		void invalidStartHandled;
		controller.beginDraw({ x: 0.05, y: 0.05 }, { clickCount: 1 });
		expect(controller.dimensionStartHintVisible).toBe(true);
		expect(controller.isDrawing).toBe(false);

		expect(handleDrawingShortcut(makeKeyEvent('Escape'), controller)).toBe(true);
		expect(controller.dimensionStartHintVisible).toBe(false);
		expect(controller.isDrawing).toBe(false);
		expect(controller.draftItem).toBeNull();

		controller.beginDraw({ x: 0.21, y: 0.2 }, { clickCount: 1 });
		controller.commitDraw();
		expect(controller.dimensionPlacementMode).toBe('pick-end');
		expect(controller.isDrawing).toBe(true);

		expect(handleDrawingShortcut(makeKeyEvent('Escape'), controller)).toBe(true);
		expect(controller.dimensionPlacementMode).toBeNull();
		expect(controller.dimensionStartHintVisible).toBe(false);
		expect(controller.isDrawing).toBe(false);
		expect(controller.draftItem).toBeNull();
	});

	it('Escape cancels armed library asset placement without clearing the existing selection', async () => {
		vi.spyOn(libraryAssetService, 'saveDrawingLibraryState').mockImplementationOnce(async (state) => state);
		const controller = new DrawingController();
		controller.setEnabled(true);
		controller.setImageContext('library-placement-escape.png', 100, 100);
		controller.displayW = 100;
		controller.displayH = 100;
		controller.items = [
			{ id: 'seed-line', type: 'line', color: '#111111', width: 2, opacity: 1, createdAt: 1, x1: 0.2, y1: 0.2, x2: 0.4, y2: 0.2 }
		];
		controller.selectItemById('seed-line');
		await controller.saveSelectionAsLibraryAsset();
		const assetId = controller.activeDrawingLibraries
			.flatMap((library) => library.items)
			.find((asset) => asset.libraryId)?.id;

		expect(assetId).toBeTruthy();
		expect(controller.startDrawingLibraryAssetPlacement(assetId!)).toBe(true);
		expect(controller.hasPendingLibraryAssetPlacement).toBe(true);

		expect(handleDrawingShortcut(makeKeyEvent('Escape'), controller)).toBe(true);
		expect(controller.hasPendingLibraryAssetPlacement).toBe(false);
		expect(controller.selectedItemIds).toEqual(['seed-line']);
	});

	it('Enter exits line tool edit mode after selecting a line', () => {
		const controller = new DrawingController();
		controller.setEnabled(true);
		controller.displayW = 100;
		controller.displayH = 100;
		controller.items = [
			{ id: 'line-1', type: 'line', color: '#111111', width: 2, opacity: 1, createdAt: 1, x1: 0.2, y1: 0.2, x2: 0.8, y2: 0.2 }
		];
		controller.setTool('line');

		controller.beginDraw({ x: 0.5, y: 0.2 }, { clickCount: 1 });
		controller.commitDraw();
		expect(controller.selectedItemIds).toEqual(['line-1']);

		expect(handleDrawingShortcut(makeKeyEvent('Enter'), controller)).toBe(true);
		expect(controller.selectedItemIds).toEqual([]);
		expect(controller.selectionInteraction.mode).toBe('none');
		expect(controller.isDrawing).toBe(false);
	});

	it('blocks tool switching while text editing except Escape cancel', () => {
		const controller = makeController();
		controller.setTool('text');
		controller.beginDraw({ x: 0.2, y: 0.2 });
		expect(controller.isTextEditing).toBe(true);

		expect(handleDrawingShortcut(makeKeyEvent('b'), controller)).toBe(false);
		expect(controller.activeTool).toBe('text');

		expect(handleDrawingShortcut(makeKeyEvent('Escape'), controller)).toBe(true);
		expect(controller.isTextEditing).toBe(false);
	});

	it('allows ArrowLeft nudge when editable target is focused and a line is selected', () => {
		const target = document.createElement('input');
		const controller = makeController();
		controller.setImageContext('nudge.png', 100, 100);
		controller.items = [
			{ id: 'line-1', type: 'line', color: '#111111', width: 2, opacity: 1, createdAt: 1, x1: 0.2, y1: 0.2, x2: 0.8, y2: 0.2 }
		];
		controller.selectItemById('line-1');

		expect(handleDrawingShortcut(makeKeyEvent('ArrowLeft', { target }), controller)).toBe(true);
		expect(controller.selectedItem).toMatchObject({ x1: 0.19, x2: 0.79 });
	});

	it('allows tool switch hotkey from focused input while eraser is active', () => {
		const target = document.createElement('input');
		const controller = makeController();
		controller.setTool('eraser');

		expect(handleDrawingShortcut(makeKeyEvent('l', { target }), controller)).toBe(true);
		expect(controller.activeTool).toBe('line');
	});

	it('switches eraser mode to segment/point with Shift+E and Shift+Alt+E', () => {
		const controller = makeController();
		controller.setTool('eraser');

		expect(handleDrawingShortcut(makeKeyEvent('e', { shiftKey: true }), controller)).toBe(true);
		expect(controller.eraserMode).toBe('segment');

		expect(handleDrawingShortcut(makeKeyEvent('e', { shiftKey: true, altKey: true }), controller)).toBe(true);
		expect(controller.eraserMode).toBe('point');
	});
});
