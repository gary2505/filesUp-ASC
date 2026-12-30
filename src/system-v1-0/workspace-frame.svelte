<script lang="ts">
	import { onMount, type Snippet } from 'svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import HistoryArrows from './history-arrows.svelte';
	import ToolIcon from './tool-icon.svelte';

	let { title, icon, subtitle, actions, children, navigationDisabled = false }: {
		title: string;
		icon: 'monitor' | 'cleanup' | 'storage' | 'privacy' | 'apps' | 'duplicates' | 'scan' | 'history';
		subtitle: Snippet;
		actions: Snippet;
		children: Snippet;
		navigationDisabled?: boolean;
	} = $props();

	const id = $props.id();
	let heading: HTMLHeadingElement;
	onMount(() => heading.focus({ preventScroll: true }));
</script>

<Scrollbar id={`${id}-workspace`} as="section" ariaLabel={title} class="h-full">
	<div class="dashboard system-ui">
		<header class="dashboard-header">
			<div class="basis-full"><HistoryArrows disabled={navigationDisabled} /></div>
			<div class="dashboard-heading">
				<span class="heading-icon" class:scan-icon={icon === 'scan'}><ToolIcon name={icon} /></span>
				<div>
					<h1 bind:this={heading} tabindex="-1">{title}</h1>
					<div class="subtitle">{@render subtitle()}</div>
				</div>
			</div>
			{@render actions()}
		</header>
		<div class="dashboard-content">{@render children()}</div>
	</div>
</Scrollbar>

<style>
	.dashboard {
		--surface: oklch(var(--b1));
		--ink: oklch(var(--bc));
		--muted: oklch(var(--bc) / .8);
		--edge: color-mix(in srgb, var(--surface) 61%, #5b9de8);
		--card: color-mix(in srgb, var(--surface) 92%, #a7ccf9);
		--card-shadow: 0 1px 2px #144fa136, 0 7px 15px #2265bb13;
		container-type: inline-size;
		min-height: 100%;
		color: var(--ink);
		background: linear-gradient(135deg, var(--surface) -10%, color-mix(in srgb, var(--surface) 77%, #76bdf5) 49%, color-mix(in srgb, var(--surface) 87%, #a4d7ff));
	}

	.dashboard-header {
		position: relative;
		isolation: isolate;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		min-height: clamp(7.5rem, 12cqi, 10rem);
		padding: 1.2rem clamp(1.15rem, 3.3cqi, 2.2rem);
		overflow: hidden;
	}

	.dashboard-header::before, .dashboard-header::after {
		position: absolute;
		z-index: -1;
		inset: 0;
		pointer-events: none;
		content: '';
	}

	.dashboard-header::before {
		background: radial-gradient(ellipse at 114% 103%, #1ee2ff 1%, #0067f2 31%, transparent 32%),
			radial-gradient(ellipse at 115% 129%, #43cbff 16%, #006af2 42%, #4abcfb 47%, transparent 49%);
		mask-image: linear-gradient(90deg, transparent 52%, #000 75%);
	}

	.dashboard-header::after {
		background: radial-gradient(ellipse at 114% 128%, transparent 41%, #21b8fb65 42%, #c5f1ff80 45%, transparent 46%);
		mask-image: linear-gradient(90deg, transparent 55%, #000 86%);
	}

	.dashboard-heading { display: flex; align-items: center; gap: clamp(.7rem, 1.65cqi, 1.35rem); }
	.heading-icon { display: inline-flex; align-items: center; font-size: clamp(2.65rem, 5.8cqi, 5.15rem); }
	.scan-icon {
		display: inline-grid;
		place-items: center;
		width: 1.2em;
		height: 1.06em;
		border-radius: .2em;
		background: linear-gradient(155deg, #13cbff, #087ef4 60%, #0450ef);
		box-shadow: 0 .08em .14em #004db940;
		color: white;
	}
	h1 { font-size: var(--system-size-xl); line-height: 1.08; font-weight: 750; letter-spacing: -.035em; }
	h1:focus { outline: none; }
	.subtitle { margin-top: .28rem; font-size: var(--system-size-md); color: var(--muted); }
	.dashboard-content { padding: 0 clamp(.8rem, 1.45cqi, 1.5rem) 1.45rem; }
	.dashboard-header :global(.system-scan-status), .dashboard-header :global(.system-scan-actions) {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: .6rem;
	}
	.subtitle :global(.system-scan-complete) {
		display: inline-grid;
		place-items: center;
		width: 1.45em;
		height: 1.45em;
		border-radius: 50%;
		background: #148719;
		color: white;
		font-weight: 750;
	}
	.dashboard-header :global(.system-scan-action) {
		min-height: clamp(2.45rem, 4.4cqi, 3.65rem);
		padding-inline: clamp(.75rem, 1.5cqi, 1.35rem);
		border: 1px solid var(--edge);
		border-radius: .85rem;
		background: var(--surface);
		box-shadow: var(--card-shadow);
		color: var(--ink);
		font-size: var(--system-size-md);
	}

	@container (max-width: 680px) {
		.dashboard-header::before, .dashboard-header::after { opacity: .55; }
	}
</style>
