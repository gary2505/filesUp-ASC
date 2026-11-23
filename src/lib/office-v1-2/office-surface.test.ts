// @vitest-environment jsdom
import { expect, it, vi } from 'vitest';
import { writable } from 'svelte/store';
import { officeSurface } from './office-surface';
import type { OfficeWorkspace } from './office-workspace';

vi.mock('./office-typing-trace', () => ({ monitorOfficeTyping: () => () => {} }));

function editor() {
	const root = document.createElement('div');
	const input = document.createElement('textarea');
	root.append(input);
	document.body.append(root);
	const workspace = {
		path: 'input.docx', state: writable({ surface: null }),
		interact: vi.fn().mockResolvedValue({ selection: null, goalX: null }),
		editText: vi.fn().mockResolvedValue(undefined),
		deleteText: vi.fn().mockResolvedValue(undefined), history: vi.fn().mockResolvedValue(undefined)
	};
	const controller = officeSurface(root, { workspace: workspace as unknown as OfficeWorkspace, input, enabled: true, onComposition: vi.fn(), onFocus: vi.fn() });
	return { input, workspace, close: () => { controller.destroy(); root.remove(); } };
}

it('commits IME text once and preserves the next ordinary character', () => {
	const { input, workspace, close } = editor();
	input.dispatchEvent(new CompositionEvent('compositionstart'));
	input.dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertCompositionText', data: '你', isComposing: true, cancelable: true }));
	expect(workspace.editText).not.toHaveBeenCalled();
	input.dispatchEvent(new CompositionEvent('compositionend', { data: '你好' }));
	input.dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertFromComposition', data: '你好', cancelable: true }));
	input.dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertText', data: 'é', cancelable: true }));
	expect(workspace.editText.mock.calls).toEqual([['你好', 'composition'], ['é', 'typing']]);
	close();
});

it('routes all navigation keys to selection only, including extending a selection', async () => {
	const { input, workspace, close } = editor();
	workspace.interact.mockClear();
	for (const key of ['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End']) {
		input.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey: true, cancelable: true }));
	}
	await Promise.resolve();
	expect(workspace.interact.mock.calls.map(([request]) => request.direction)).toEqual(['up', 'down', 'pageUp', 'pageDown', 'lineStart', 'lineEnd']);
	for (const [request] of workspace.interact.mock.calls) expect(request.extend).toBe(true);
	expect(workspace.editText).not.toHaveBeenCalled();
	expect(workspace.deleteText).not.toHaveBeenCalled();
	close();
});

it('routes repeated deletion and multiline paste through the authoritative workspace', () => {
	const { input, workspace, close } = editor();
	for (let index = 0; index < 100; index++) input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Backspace', repeat: index > 0, cancelable: true }));
	expect(workspace.deleteText).toHaveBeenCalledTimes(100);
	const paste = new Event('paste', { cancelable: true });
	Object.defineProperty(paste, 'clipboardData', { value: { getData: () => 'é👩‍💻\n中文' } });
	input.dispatchEvent(paste);
	expect(workspace.editText).toHaveBeenCalledWith('é👩‍💻\n中文', 'paste');
	close();
});
