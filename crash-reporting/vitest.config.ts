import { defineConfig } from 'vitest/config';
import { svelte, vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';

export default defineConfig({
	plugins: [svelte({ configFile: false, preprocess: vitePreprocess() })],
	resolve: {
		conditions: ['browser'],
		alias: {
			$lib: fileURLToPath(new URL('../src/lib', import.meta.url)),
			$taskflow: fileURLToPath(new URL('../src/taskflow', import.meta.url))
		}
	},
	test: { maxWorkers: 1, minWorkers: 1 }
});
