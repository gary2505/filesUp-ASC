import adapter from '@sveltejs/adapter-static';
import { createRecoveryTemplate } from './crash-reporting/fallback/template.mjs';
import { fileURLToPath } from 'node:url';

// Generate the recovery-instrumented src/app.html SvelteKit reads from its
// default location — `kit.files.appTemplate` is deprecated, so the generator
// runs at config load instead of overriding the path.
createRecoveryTemplate(fileURLToPath(new URL('.', import.meta.url)));

/** @type {import('@sveltejs/kit').Config} */
const config = {
	compilerOptions: {
		// Enable Svelte 5 runes for better reactivity and performance
		runes: true
	},
	kit: {
		adapter: adapter({
			pages: 'build',
			assets: 'build',
			fallback: '200.html',
			precompress: false,
			strict: false
		}),
		// No adapter needed for direct Tauri/Svelte dev
		alias: {
			$taskflow: './src/taskflow'
		}
	},
	onwarn: (warning, handler) => {
		// Suppress CSS @apply warnings from Tailwind
		if (warning.code === 'css-unused-selector' && warning.message.includes('@apply')) {
			return;
		}
		// Suppress CSS unknown at-rule warnings for @apply
		if (warning.code === 'css-unknown-at-rule' && warning.message.includes('@apply')) {
			return;
		}
		// Call the default handler for other warnings
		handler(warning);
	}
};

export default config;
