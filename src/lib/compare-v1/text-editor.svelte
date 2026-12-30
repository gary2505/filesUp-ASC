<script lang="ts">
	import { onMount } from 'svelte';
	import { Compartment, EditorState } from '@codemirror/state';
	import { defaultKeymap } from '@codemirror/commands';
	import { search, searchKeymap } from '@codemirror/search';
	import { drawSelection, EditorView, highlightSpecialChars, keymap, lineNumbers } from '@codemirror/view';
	import { codeEditorTheme } from '$lib/P3/Preview/codemirror/cm-theme';
	import { configureEditorLanguage } from '$lib/P3/Preview/codemirror/cm-language';
	import { compareEditorConfig, useComparison } from './store.svelte';
	import type { SideState } from './types';
	import { extensionOf, toLf } from './utils';

	const fileCompare = useComparison();

	let { file, label, autofocus }: { file: SideState; label: string; autofocus: boolean } = $props();
	let host: HTMLDivElement;
	const language = new Compartment();

	function record(view: EditorView): void {
		const { anchor, head } = view.state.selection.main;
		fileCompare.recordPosition(file, {
			anchor, head, top: view.scrollDOM.scrollTop, left: view.scrollDOM.scrollLeft, editing: true
		});
	}

	onMount(() => {
		const position = file.position;
		const initial = fileCompare.editorState(file).update({
			effects: compareEditorConfig.reconfigure([
				lineNumbers(), drawSelection(), highlightSpecialChars(), codeEditorTheme(),
				search({ top: true }), keymap.of([...searchKeymap, ...defaultKeymap]),
				language.of([]),
				EditorView.contentAttributes.of({ 'aria-label': label }),
				EditorView.clipboardInputFilter.of(toLf),
				EditorState.transactionFilter.of((transaction) =>
					transaction.docChanged && (fileCompare.saving || fileCompare.closePrompt) ? [] : transaction),
				EditorView.updateListener.of((update) => {
					if (update.selectionSet || update.docChanged) record(update.view);
				}),
				EditorView.domEventHandlers({ scroll: (_event, view) => { record(view); } })
			])
		});
		fileCompare.acceptEditor(file, initial);
		const view = new EditorView({
			parent: host,
			state: initial.state,
			dispatchTransactions(transactions, editor) {
				editor.update(transactions);
				for (const transaction of transactions) fileCompare.acceptEditor(file, transaction);
			}
		});
		const detach = fileCompare.attachEditor(file, view);
		const stopLanguage = configureEditorLanguage(view, language, extensionOf(file.path));
		if (autofocus) view.focus();
		const frame = requestAnimationFrame(() => {
			view.scrollDOM.scrollTop = position?.top ?? 0;
			view.scrollDOM.scrollLeft = position?.left ?? 0;
		});
		return () => {
			cancelAnimationFrame(frame);
			stopLanguage?.();
			detach();
			view.destroy();
		};
	});
</script>

<div class="h-full min-h-0" data-compare-editor bind:this={host}></div>
