<script lang="ts">
	import ClockIcon from '$lib/ui/icons/clock.svelte';

	let { name }: { name: 'monitor' | 'cleanup' | 'storage' | 'privacy' | 'startup' | 'apps' | 'duplicates' | 'scan' | 'history' } = $props();
</script>

<span class={`icon ${name}`} aria-hidden="true">
	{#if name === 'monitor' || name === 'scan'}
		<span class="pulse"></span>
	{:else if name === 'cleanup'}
		🧹
	{:else if name === 'privacy'}
		<span class="globe"></span>
	{:else if name === 'startup'}
		⏻
	{:else if name === 'apps'}
		<i></i><i></i><i></i><i></i>
	{:else if name === 'duplicates'}
		<i></i><i></i>
	{:else if name === 'history'}
		<ClockIcon title="" />
	{/if}
</span>

<style>
	.icon {
		position: relative;
		display: inline-grid;
		flex: none;
		place-items: center;
		width: 1em;
		height: 1em;
		line-height: 1;
		font-size: inherit;
	}

	.monitor {
		width: 1.15em;
		height: .78em;
		margin-bottom: .2em;
		border: 1px solid #58d6ff;
		border-radius: .15em;
		background: linear-gradient(155deg, #13cbff, #087ef4 60%, #0450ef);
		box-shadow: 0 .08em .14em #004db940, inset 0 -.04em .08em #0057e7;
	}

	.monitor::after {
		position: absolute;
		top: 100%;
		width: .56em;
		height: .22em;
		background: linear-gradient(90deg, #118bff, #0054eb);
		clip-path: polygon(40% 0, 60% 0, 60% 55%, 95% 55%, 100% 75%, 100% 100%, 0 100%, 0 75%, 5% 55%, 40% 55%);
		content: '';
	}

	.pulse {
		width: .65em;
		height: .42em;
		background: #effbff;
		clip-path: polygon(0 46%, 25% 46%, 40% 0, 56% 80%, 68% 38%, 76% 54%, 100% 54%, 100% 65%, 73% 65%, 69% 58%, 54% 100%, 39% 20%, 29% 57%, 0 57%);
	}

	.cleanup { filter: drop-shadow(0 .06em .06em #9b5e253e); }

	.storage {
		width: .88em;
		height: .88em;
		border-radius: 50%;
		background: conic-gradient(from 10deg, #ffdb33 0 19%, #ff38ab 19% 33%, #7c55fa 33% 43%, #08b6ff 43% 100%);
		box-shadow: inset .03em .05em .13em #fff8, inset -.05em -.06em .1em #0135c974, 0 .07em .12em #003dbe42;
	}

	.privacy {
		color: #eafffb;
		filter: drop-shadow(0 .06em .07em #00796a55);
	}

	.privacy::before {
		position: absolute;
		inset: .02em .06em;
		clip-path: polygon(50% 0, 71% 10%, 98% 15%, 97% 53%, 88% 72%, 72% 87%, 50% 100%, 28% 87%, 12% 72%, 3% 53%, 2% 15%, 29% 10%);
		background: linear-gradient(145deg, #62f6dd, #00bda6 58%, #008882);
		content: '';
	}

	.globe {
		position: relative;
		width: .45em;
		height: .45em;
		border: .035em solid currentColor;
		border-radius: 50%;
	}

	.globe::before, .globe::after {
		position: absolute;
		inset: -.025em .07em;
		border-inline: .03em solid currentColor;
		border-radius: 50%;
		content: '';
	}

	.globe::after {
		transform: rotate(90deg);
	}

	.startup {
		color: #087bf3;
		text-shadow: 0 .035em #0043b7, 0 .08em .14em #005ce85c;
		font-weight: 700;
	}

	.apps {
		grid-template: repeat(2, .36em) / repeat(2, .36em);
		align-content: center;
		justify-content: center;
		gap: .07em;
	}

	.apps i {
		width: 100%;
		height: 100%;
		border-radius: .075em;
		background: linear-gradient(135deg, #62e1ff, #079cee);
		box-shadow: inset 0 1px #ffffff60, 0 .04em .06em #1b5aba3c;
	}

	.apps i:nth-child(2) { background: linear-gradient(135deg, #ffe980, #ffb800); }
	.apps i:nth-child(3) { background: linear-gradient(135deg, #c690ff, #7c35ee); }
	.apps i:nth-child(4) { background: linear-gradient(135deg, #ff98d5, #f5259e); }

	.duplicates i {
		position: absolute;
		inset: .07em .27em .16em .13em;
		border-radius: .1em;
		background: linear-gradient(145deg, #c493ff, #7738ed);
		box-shadow: inset 0 1px #fff8, 0 .06em .08em #5c1db342;
	}

	.duplicates i:last-child {
		inset: .22em .1em .05em .33em;
		clip-path: polygon(0 0, 70% 0, 100% 27%, 100% 100%, 0 100%);
	}

	.duplicates i:last-child::before {
		position: absolute;
		top: .23em;
		left: .1em;
		width: .31em;
		height: .035em;
		border-radius: .04em;
		background: #f3e7ff;
		box-shadow: 0 .1em #f3e7ff, 0 .2em #f3e7ff;
		content: '';
	}

	.scan {
		width: .74em;
		height: .74em;
		margin-inline-end: .18em;
		border: .09em solid currentColor;
		border-radius: 50%;
	}

	.scan .pulse { width: .42em; height: .27em; background: currentColor; }
	.history { color: #066eed; }
	.history :global(svg) { width: 1em; height: 1em; }

	.scan::after {
		position: absolute;
		top: 100%;
		left: 85%;
		width: .34em;
		height: .1em;
		transform: rotate(45deg);
		transform-origin: left;
		border-radius: .1em;
		background: currentColor;
		content: '';
	}
</style>
