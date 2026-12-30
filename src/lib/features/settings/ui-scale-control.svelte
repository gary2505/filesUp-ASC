<script lang="ts">
	import { tFallback } from '$lib/features/languages/i18n';
	import { isMacStore } from '$lib/stores/platform-store';
	import Input from '$lib/ui/tpl/input.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import { changeUiScale, parseScaleInput, scaleOptions, uiScale } from './ui-scale.svelte';

	let { id }: { id: string } = $props();
	let draft = $state('');
	let edited = false;
	let selected = $derived(
		scaleOptions.find((item) => Number(item.value) === uiScale.percent)?.value ?? ''
	);
	let modifier = $derived($isMacStore ? '⌘' : 'Ctrl');
	$effect(() => {
		draft = String(uiScale.percent);
		edited = false;
	});

	function commit() {
		const percent = edited ? parseScaleInput(draft) : null;
		edited = false;
		draft = String(uiScale.percent);
		if (percent !== null) void changeUiScale({ action: 'set', percent });
	}

	function editKey(event: KeyboardEvent) {
		if (event.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return;
		if (event.key === 'Escape') edited = false;
		event.preventDefault();
		event.stopPropagation();
		(event.currentTarget as HTMLInputElement).blur();
	}
</script>

<div
	{id}
	dir="ltr"
	class="flex shrink-0 items-center gap-1 text-xs"
	style="-webkit-app-region: no-drag;"
	title={`${$tFallback('uiScale.label', 'App scale')} (${modifier}+= / ${modifier}+- / ${modifier}+0)`}
>
	<div
		class="flex h-8 items-center rounded-md border border-base-300 bg-base-100 focus-within:border-primary"
	>
		<div
			class="h-full w-12 [&>input]:h-full [&>input]:bg-transparent [&>input]:px-0 [&>input]:pl-1 [&>input]:text-right [&>input]:text-xs"
		>
			<Input
				id={`${id}-input`}
				bind:value={draft}
				borderless
				inputmode="decimal"
				ariaLabel={$tFallback('uiScale.label', 'App scale')}
				onfocus={(event) => (event.currentTarget as HTMLInputElement).select()}
				oninput={() => {
					edited = true;
				}}
				onblur={commit}
				onkeydown={editKey}
			/>
		</div>
		<span aria-hidden="true">%</span>
		<Select
			id={`${id}-presets`}
			size="sm"
			borderWidth={0}
			items={scaleOptions}
			value={selected}
			ariaLabel={$tFallback('uiScale.presets', 'App scale presets')}
			class="h-full [&>button]:h-full [&>button]:w-7 [&>button]:bg-transparent [&>button]:px-1 [&>button>span]:sr-only"
			onchange={(value) => changeUiScale({ action: 'set', percent: Number(value) })}
		/>
	</div>
	{#if uiScale.failed}
		<span
			role="alert"
			class="text-error"
			title={$tFallback('uiScale.failed', 'Could not apply app scale')}
			aria-label={$tFallback('uiScale.failed', 'Could not apply app scale')}>!</span
		>
	{/if}
</div>
