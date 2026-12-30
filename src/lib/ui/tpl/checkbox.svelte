<script lang="ts">
	let { checked, indeterminate = false, disabled = false, ariaLabel, selectedBackground, onchange }: {
		checked: boolean;
		indeterminate?: boolean;
		disabled?: boolean;
		ariaLabel: string;
		selectedBackground?: string;
		onchange: (checked: boolean) => void;
	} = $props();
	let fill = $derived(checked || indeterminate ? selectedBackground : undefined);
</script>

<input type="checkbox" class="checkbox checkbox-xs shrink-0 rounded-none"
	{checked} {indeterminate} {disabled} aria-label={ariaLabel}
	style:--chkbg={fill} style:background-color={fill} style:border-color={fill}
	style:--chkfg={fill ? '#082f49' : undefined}
	onchange={(event) => onchange(event.currentTarget.checked)} />
