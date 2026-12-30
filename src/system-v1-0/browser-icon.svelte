<script lang="ts">
	import type { CleanupBrowser } from './browser-privacy-model';
	let { browser }: { browser: CleanupBrowser } = $props();
</script>

<span class={`browser-icon ${browser}`} aria-hidden="true"></span>

<style>
	.browser-icon {
		position: relative;
		display: inline-grid;
		place-items: center;
		flex: none;
		width: 1.25em;
		height: 1.25em;
		border-radius: 50%;
		box-shadow: inset 0 1px 2px #ffffff70, 0 2px 4px #09245126;
	}
	.chrome { background: conic-gradient(from -41deg, #ed3d31 0deg 123deg, #ffd243 123deg 245deg, #19a956 245deg); }
	.chrome::after {
		width: .59em;
		height: .59em;
		border-radius: 50%;
		border: .055em solid #e3f5ff;
		background: linear-gradient(145deg, #2bc6fa, #0673e1);
		content: '';
	}
	.edge { background: radial-gradient(circle at 63% 29%, #7efbc3, transparent 35%), conic-gradient(from -45deg, #1dd2b0, #02a087, #0d307e, #047bec, #1dd2b0); }
	.edge::after { width: .6em; height: .45em; margin: .15em 0 0 .25em; border-radius: 75% 35% 70% 40%; transform: rotate(-25deg); background: #e4fbff; content: ''; }
	.firefox { background: radial-gradient(circle at 48% 60%, #8e3fde 0 40%, transparent 41%), conic-gradient(from -20deg, #ffe45e, #f68a1d, #e23364, #ff8420, #ffe45e); }
	.firefox::after { width: .63em; height: .34em; margin: .16em 0 0 -.2em; border-radius: 75% 20% 90% 20%; transform: rotate(32deg); background: linear-gradient(145deg, #ffea47, #f94c44); content: ''; }
</style>
