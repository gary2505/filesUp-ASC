// 🔍 SEARCH: "save keymap" - Mod-S (Ctrl+S / Cmd+S) binding for the code editor
import { keymap, type KeyBinding } from '@codemirror/view';
import type { Extension } from '@codemirror/state';

export function editorSaveKeyBinding(onSave: () => void): KeyBinding {
	return {
		key: 'Mod-s',
		preventDefault: true,
		run() {
			onSave();
			return true;
		}
	};
}

// Only fires while the editor is focused.
export function editorSaveKeymap(onSave: () => void): Extension {
	return keymap.of([editorSaveKeyBinding(onSave)]);
}
