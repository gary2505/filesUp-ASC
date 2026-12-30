<!--
FILE: src/lib/P2/DriverIcon.svelte
PURPOSE: Inline component version of driver.svg — the dark-green backdrop gradient
	flips to white under light DaisyUI themes (user rule: light → white, dark → dark).
TRIGGER: Used by this-PC.svelte (header icon + one per drive row).
NOTE: SVG defs ids are document-global — every id/url(#ref) carries idSuffix because
	multiple instances render at once (same collision P1 hit with the indicator svg).
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { currentTheme } from '$lib/features/settings/settings-store';

	// DaisyUI dark themes from the theme switcher — same set as paletteForTheme (syntax-colors.ts)
	const DARK_THEMES = new Set(['dark', 'synthwave', 'halloween', 'luxury', 'night', 'coffee']);

	let {
		width = 40,
		height = 39,
		idSuffix = '',
		class: cls = ''
	}: {
		width?: number;
		height?: number;
		idSuffix?: string | number;
		class?: string;
	} = $props();

	let dark = $state(false);
	currentTheme.subscribe((t) => (dark = DARK_THEMES.has(t ?? 'light')));
</script>

<svg
	xmlns="http://www.w3.org/2000/svg"
	width={width}
	height={height}
	viewBox="0 0 372 361"
	role="img"
	aria-labelledby="drv-title-{idSuffix} drv-desc-{idSuffix}"
	class={cls}
>
	<title id="drv-title-{idSuffix}">{$uiText("ui.p2.glowing_green_database_hard_drive" /* Glowing green database hard drive */, "Glowing green database hard drive")}</title>
	<desc id="drv-desc-{idSuffix}">
		{$uiText("ui.p2.vector_illustration_of_a_metallic_external_disk_drive" /* Vector illustration of a metallic external disk drive with a green database icon, front drive slot, and green indicator light. */, "Vector illustration of a metallic external disk drive with a green database icon, front drive slot, and green indicator light.")}
	</desc>
	<defs>
		<radialGradient id="drv-bg-{idSuffix}" cx="49%" cy="59%" r="78%">
			{#if dark}
				<stop offset="0" stop-color="#103b1d" />
				<stop offset=".46" stop-color="#05220e" />
				<stop offset="1" stop-color="#000c08" />
			{:else}
				<stop offset="0" stop-color="#ffffff" />
				<stop offset=".46" stop-color="#f6faf6" />
				<stop offset="1" stop-color="#e9f0e9" />
			{/if}
		</radialGradient>
		<radialGradient id="drv-floor-{idSuffix}">
			<stop stop-color="#15d800" stop-opacity=".82" />
			<stop offset=".45" stop-color="#09b500" stop-opacity=".34" />
			<stop offset="1" stop-color="#03b600" stop-opacity="0" />
		</radialGradient>
		<radialGradient id="drv-face-{idSuffix}" cx="50%" cy="49%" r="65%">
			<stop offset="0" stop-color="#47c925" />
			<stop offset=".31" stop-color="#399426" />
			<stop offset=".63" stop-color="#527962" />
			<stop offset="1" stop-color="#597368" />
		</radialGradient>
		<linearGradient id="drv-housing-{idSuffix}" x1="0" y1="0" x2=".8" y2="1" gradientUnits="objectBoundingBox">
			<stop offset="0" stop-color="#f6fff7" />
			<stop offset=".19" stop-color="#ccddd4" />
			<stop offset=".47" stop-color="#91a79b" />
			<stop offset=".78" stop-color="#c9d9cc" />
			<stop offset="1" stop-color="#556f5c" />
		</linearGradient>
		<linearGradient id="drv-left-rim-{idSuffix}" x1="0" y1="0" x2="1" y2=".13">
			<stop offset="0" stop-color="#7b9c8b" />
			<stop offset=".31" stop-color="#fafffb" />
			<stop offset=".68" stop-color="#d9ebdb" />
			<stop offset="1" stop-color="#97b6a1" />
		</linearGradient>
		<linearGradient id="drv-front-top-{idSuffix}" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#e8f4ed" />
			<stop offset=".26" stop-color="#b9ccc1" />
			<stop offset=".49" stop-color="#60786d" />
			<stop offset=".72" stop-color="#1d352b" />
			<stop offset="1" stop-color="#0b2118" />
		</linearGradient>
		<linearGradient id="drv-front-panel-{idSuffix}" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#0b2118" />
			<stop offset=".27" stop-color="#02120d" />
			<stop offset=".77" stop-color="#00110b" />
			<stop offset="1" stop-color="#182c20" />
		</linearGradient>
		<linearGradient id="drv-bottom-metal-{idSuffix}" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#183529" />
			<stop offset=".58" stop-color="#8aa89a" />
			<stop offset=".83" stop-color="#4d745e" />
			<stop offset="1" stop-color="#193b29" />
		</linearGradient>
		<linearGradient id="drv-slot-{idSuffix}" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#020d09" />
			<stop offset=".22" stop-color="#142a20" />
			<stop offset=".7" stop-color="#1c3329" />
			<stop offset="1" stop-color="#0d1f16" />
		</linearGradient>
		<radialGradient id="drv-led-{idSuffix}">
			<stop offset="0" stop-color="#ffffff" stop-opacity="1" />
			<stop offset=".22" stop-color="#bbff5b" stop-opacity="1" />
			<stop offset=".47" stop-color="#36f400" stop-opacity=".88" />
			<stop offset=".72" stop-color="#00d900" stop-opacity=".38" />
			<stop offset="1" stop-color="#00fc00" stop-opacity="0" />
		</radialGradient>
		<filter id="drv-blur-{idSuffix}" x="-80%" y="-150%" width="260%" height="400%"><feGaussianBlur stdDeviation="15"/></filter>
		<filter id="drv-shadow-{idSuffix}" x="-35%" y="-55%" width="170%" height="210%">
			<feGaussianBlur in="SourceAlpha" stdDeviation="7" result="blur" />
			<feOffset in="blur" dy="10" result="offset" />
			<feComponentTransfer in="offset" result="faded"><feFuncA type="linear" slope=".7" /></feComponentTransfer>
			<feMerge><feMergeNode in="faded" /><feMergeNode in="SourceGraphic" /></feMerge>
		</filter>
		<filter id="drv-icon-glow-{idSuffix}" x="-55%" y="-80%" width="210%" height="260%">
			<feGaussianBlur in="SourceGraphic" stdDeviation="8" result="blur" />
			<feMerge><feMergeNode in="blur" /><feMergeNode in="SourceGraphic" /></feMerge>
		</filter>
		<filter id="drv-halo-{idSuffix}" x="-110%" y="-110%" width="320%" height="320%"><feGaussianBlur stdDeviation="7"/></filter>
		<clipPath id="drv-top-clip-{idSuffix}"><path d="M97 37 H255 C269 37 278 44 282 58 L311 165 C315 180 310 184 295 184 H67 C52 184 47 177 51 164 L79 57 C83 44 88 37 97 37Z"/></clipPath>
	</defs>

	<!-- Theme-dependent background (dark green ↔ white) and ambient light -->
	<rect width="372" height="361" fill="url(#drv-bg-{idSuffix})" />
	<ellipse cx="179" cy="285" rx="164" ry="58" fill="url(#drv-floor-{idSuffix})" filter="url(#drv-blur-{idSuffix})" />
	<ellipse cx="185" cy="291" rx="119" ry="18" fill="#00c900" opacity=".34" filter="url(#drv-blur-{idSuffix})" />

	<!-- Cast shadow and the molded outer casing -->
	<g filter="url(#drv-shadow-{idSuffix})">
		<path d="M100 30 H254 C272 30 282 36 289 54 L335 187 Q337 193 337 204 V251 C337 272 327 283 306 284 H56 C35 284 23 274 23 253 V203 Q23 192 28 180 L72 52 C78 36 85 30 100 30Z" fill="url(#drv-housing-{idSuffix})" stroke="#668b70" stroke-width="1.4" />
		<!-- A soft metal edge wrapping the side -->
		<path d="M86 37 C79 40 76 47 73 55 L32 183 Q22 204 26 243 L27 259 Q30 273 42 279" fill="none" stroke="url(#drv-left-rim-{idSuffix})" stroke-width="7" opacity=".78" />
		<path d="M263 32 Q282 36 288 55 L334 189 Q338 204 335 250 Q334 269 322 278" fill="none" stroke="#b9d3b8" stroke-width="3.2" opacity=".55" />
		<!-- Green-tinted top face -->
		<path d="M97 37 H255 C269 37 278 44 282 58 L311 165 C315 180 310 184 295 184 H67 C52 184 47 177 51 164 L79 57 C83 44 88 37 97 37Z" fill="url(#drv-face-{idSuffix})" stroke="#779c82" stroke-width="1" />
		<g clip-path="url(#drv-top-clip-{idSuffix})">
			<ellipse cx="186" cy="110" rx="105" ry="85" fill="#14e200" opacity=".22" filter="url(#drv-blur-{idSuffix})" />
			<path d="M90 31 Q75 35 68 56 L40 172 Q40 191 60 193" fill="none" stroke="#ffffff" stroke-width="14" opacity=".24" filter="url(#drv-blur-{idSuffix})" />
		</g>
		<!-- Upper lip: glossy silver sloping towards the front -->
		<path d="M48 178 Q50 192 69 192 H298 Q316 192 315 174 L329 185 Q340 201 333 215 Q326 198 306 198 H57 Q37 198 28 216 Q21 200 32 187Z" fill="url(#drv-housing-{idSuffix})" />
		<path d="M30 194 Q33 206 53 206 H313 Q329 206 334 195 L334 253 Q333 274 311 280 H55 Q28 279 27 255 V209 Q27 199 30 194Z" fill="url(#drv-front-top-{idSuffix})" />
		<!-- Metallic bottom edge -->
		<path d="M27 252 Q29 276 54 279 H305 Q330 279 335 253 L334 264 Q327 284 308 285 H54 Q32 285 25 263Z" fill="url(#drv-bottom-metal-{idSuffix})" opacity=".88" />
		<path d="M34 204 Q38 199 55 198 H307 Q326 198 331 207" stroke="#e4f5e9" opacity=".55" stroke-width="2.3" fill="none" />
		<!-- Recessed black front panel -->
		<rect x="43" y="209" width="276" height="61" rx="16" fill="url(#drv-front-panel-{idSuffix})" stroke="#4d6e5c" stroke-width="1.7" />
		<path d="M57 211 H306 Q313 211 317 218" fill="none" stroke="#83a797" stroke-width="1" opacity=".46" />
		<!-- Drive opening -->
		<rect x="64" y="226" width="181" height="25" rx="11" fill="#000b07" />
		<rect x="66" y="228" width="178" height="21" rx="10" fill="url(#drv-slot-{idSuffix})" stroke="#234c30" stroke-width=".9" />
		<path d="M77 229 H231" stroke="#426c56" stroke-width="1.6" opacity=".32" stroke-linecap="round" />
		<!-- Front power/status LED -->
		<circle cx="281" cy="238" r="22" fill="url(#drv-led-{idSuffix})" filter="url(#drv-halo-{idSuffix})" />
		<circle cx="281" cy="238" r="15.4" fill="#23ec00" opacity=".50" filter="url(#drv-halo-{idSuffix})" />
		<circle cx="281" cy="238" r="11.4" fill="#24fa0b" />
		<circle cx="281" cy="237" r="8.1" fill="#f3ffca" />
		<circle cx="279.5" cy="235.4" r="4.2" fill="#ffffff" opacity=".83" />
	</g>

	<!-- White database-cylinder line icon with a green halo -->
	<g fill="none" stroke="#f6fff2" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" filter="url(#drv-icon-glow-{idSuffix})">
		<path d="M231 80 C231 89.8 208 97 180 97 S129 89.8 129 80 152 63 180 63 231 70.2 231 80Z" />
		<path d="M129 80 V134 C129 144.2 152 151 180 151 S231 144.2 231 134 V80" />
		<path d="M129 106 C129 116.5 152 123.7 180 123.7 S231 116.5 231 106" />
	</g>
</svg>
