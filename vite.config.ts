import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';
import path from 'path';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
	plugins: [sveltekit()],
	clearScreen: false,
	server: {
		// 🔧 1430 (not the Tauri-default 1420): fractalApp's dev server also pins
		// 1420 on 127.0.0.1 — sharing the number across IPv4/IPv6 let WebView2's
		// `localhost` resolution fetch modules from the WRONG project and HMR
		// updates silently died. Unique port keeps the two apps fully separate.
		port: 1430,
		strictPort: true,
		host: host || false,
		// Prepare the Explorer modules while Tauri starts. Vite still watches both files.
		warmup: {
			clientFiles: ['./src/lib/layout/tabs/Tab1Layout.svelte', './src/lib/P2/FolderTreePanel.svelte']
		},
		fs: {
			allow: ['..'] // Allow serving files from parent directory (fixes Chrome DevTools)
		},
		hmr: host
			? {
					protocol: 'ws',
					host,
					port: 1431,
					overlay: true // Show HMR errors as overlay instead of white screen
				}
			: {
					overlay: true // Show HMR errors as overlay instead of white screen
				},
		watch: {
			ignored: ['**/src-tauri/**'],
			// 🔧 Better file watching on Windows (prevents ERR_NETWORK_CHANGED)
			usePolling: false, // Use native FS events for better performance
			// Debounce to reduce rapid reload issues
			awaitWriteFinish: {
				stabilityThreshold: 100,
				pollInterval: 100
			}
		}
	},
	optimizeDeps: {
		// Discover npm dependencies for deferred views before first use can trigger a reload.
		entries: [
			'src/routes/**/*.svelte',
			'src/lib/layout/tabs/*.svelte',
			'src/lib/P3/FolderTreePanel.svelte',
			'src/lib/P3/Preview/{P3-preview,preview-window}.svelte',
			'src/lib/P3/Preview/quickview/previewers/QuickDocx.svelte',
			'src/lib/global-search-v1/global-search.svelte',
			'src/lib/features/settings/settings-modal.svelte',
			'src/lib/file-converter/converter-v1-0/panel.svelte',
			'src/lib/sysWatch/sys-watch-panel.svelte',
			'src/lib/compare-v1/main.svelte',
			'src/lib/features/compare/folder-comparison.svelte',
			'src/lib/features/pdf-workspace/pdf-workspace.svelte',
			'src/lib/features/pdf-js-v2/components/pdf-v2-workspace.svelte',
			'src/lib/office-v1-2/office-preview.svelte'
		],
		include: ['pdfjs-dist']
	},
	resolve: {
		// jsdom tests mount client components through Svelte's browser export.
		conditions: process.env.VITEST ? ['browser', 'module', 'development|production'] : undefined,
		alias: {
			$lib: path.resolve('./src/lib'),
			$taskflow: path.resolve('./src/taskflow')
		}
	},
	// Only externalize for SSR build, not dev
	build: {
		target: ['es2021', 'chrome100', 'safari13'],
		rollupOptions: {
			output: {
				onlyExplicitManualChunks: true,
				manualChunks(id) {
					// Keep the controller and its drawing helpers together, separate from the UI.
					if (id.includes('/src/lib/P3/Preview/drawing/') && id.endsWith('.ts')) {
						return 'drawing-engine';
					}

					// Keep Markdown's renderer and parser data out of the preview UI chunk.
					if (/\/node_modules\/(?:markdown-it|entities|linkify-it|mdurl|punycode\.js|uc\.micro)\//.test(id)) {
						return 'markdown-renderer';
					}
				}
			},
			external: (id) => {
				// Only externalize Tauri imports during SSR build
				return process.env.BUILDING_SSR === 'true' && id.startsWith('@tauri-apps/');
			}
		}
	},
	ssr: {
		// Let Rollup remove editor imports that are only used by the client.
		noExternal: [/^@codemirror\//, 'codemirror', 'codemirror-lang-svelte'],
		external: [
			'@tauri-apps/api/tauri',
			'@tauri-apps/api/core',
			'@tauri-apps/api/fs',
			'@tauri-apps/api/path',
			'@tauri-apps/api/window',
			'@tauri-apps/api/dialog',
			'@tauri-apps/api/event',
			'@tauri-apps/api/shell'
		]
	}
});
