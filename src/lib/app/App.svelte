<!--
====================================================================
FILE: src/lib/app/App.svelte
LINES: ~500
USED BY: src/routes/+page.svelte
PURPOSE: Top-level Svelte application component that coordinates i18n, settings bootstrap, orchestrated startup, and global error boundary.
TRIGGER: Imported in src/routes/+page.svelte and rendered as the main app component after main.ts side-effects.
EVENT FLOW: onMount → await i18n ready → initialize settings → run orchestrated startup → render AppLayout with error handlers
FUNCTIONS: debugCSSTokens, error handlers, lifecycle hooks
CRITICAL:
- Await i18n readiness before rendering to prevent untranslated UI
- Guard against component destroy during async startup operations
- Maintain global error boundary and bug reporting integration
====================================================================
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import AppLayout from '$lib/layout/AppLayout.svelte';
	import Toaster from '$lib/features/toast/toaster.svelte';
	import Toast from '$lib/features/toast/toast.svelte';
	import ToastCenter from '$lib/features/toast/toast-center.svelte';
	import SnackbarHost from '$lib/features/ui/SnackbarHost.svelte';
	import SingleConflictDialog from '$lib/folderTree/contextMenu/singleConflictDialog.svelte';
	import DeleteSnackbar from '$lib/features/ui/DeleteSnackbar.svelte';
	import PasteSnackbar from '$lib/P2/parts/PasteSnackbar.svelte';
	import PasteSnackbarP3 from '$lib/P3/parts/PasteSnackbar.svelte';
	import ErrorModal, { closeErrorModal } from '$lib/features/ui/ErrorModal.svelte';
	import ClipboardUpdateModal from '$lib/features/clipboard/ClipboardUpdateModal.svelte';
	import { bugReporter, prepareReportIdentity } from '$lib/system/bug/bug-reporter';
	import { getDiagnosticPolicy } from '$lib/system/bug/diagnostic-policy';
	import { recoveryShell } from '$lib/system/bug/recovery-state';
	import { isAppRefreshing } from '$lib/system/operations/restoration-context';
	import { operationManager } from '$lib/system/operations/operation-manager';
	import { classifyError, redactText } from '../../../crash-reporting/core/index';
	import ErrorReportDialog from '$lib/notUsedFiles/ErrorReportDialog.svelte';
	import { onMount, onDestroy, tick } from 'svelte';
	import { isTauriContext } from '$lib/shared/platform';
	import { initializeSettings, fontFamily, fontSize } from '$lib/features/settings/settings-store';
	import { getBaseFontSize, type FontSizeSetting } from '$lib/shared/fontSizeUtils';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { orchestratedStartup } from '$lib/app/startupOrchestrator';
	import { coreModule, folderTree, drawing, preview } from '$lib/settings/registry';
	import { restoreTabPreferences } from '$lib/folderTree/tab-preferences.store';
	import { flushBookmarks } from '$lib/features/bookmarks/bookmarks-store';
	import { flushBookmarkGroups } from '$lib/features/bookmarks/bookmarks-groups-store';
	import {
		loadCacheFromStorage,
		saveCacheToStorage
	} from '$lib/folderTree/properties/folder-stats-cache';
	// CRITICAL: Import windowManager early to install global destroy() guard
	import '$lib/shared/windowManager';
	// Initialize i18n system
	import '$lib/features/languages/i18n';
	import { i18nReady, isLoading as i18nLoading, locale as appLocale } from '$lib/features/languages/i18n';

	import { onWindow, DisposableBin } from '$lib/shared/eventRegistry';
	import { writeBundle } from '$taskflow/runtime/write-bundle';
	// FATAL: tmp - raw cause logging for the unload effect_update_depth_exceeded crash
	// (crash reports redact/drop the stack; llog.md keeps it for diagnosis)
	import { llog } from '$lib/system/logging/llog';

	// 🔥 PRODUCTION UPGRADE: GPS initialization
	import { gps } from '$lib/system/GPS';
	import { initExtendedSettings } from '$lib/features/settings/store-settings-type';
	import { initAutoWatch } from '$lib/services/autoWatchManager';

	// 📊 Performance monitoring
	import { perfMonitor } from '$lib/shared/performanceMonitor';

	// Create logger for this component (must be before onMount that uses it)
	const logger = createDebugLogger('App');

	console.log('🎯 [GPS] Global Processing Service initialized:', gps);

	// Initialize extended settings and auto-watch on app startup
	onMount(() => {
		let unlistenWindowClose: (() => void) | null = null;

		// Run optional initialization only during a normal launch.
		if (!recoveryShell()?.minimalMode && !recoveryShell()?.isFatal())
			(async () => {
				await initExtendedSettings();
				console.log('⚙️ [Settings] Extended settings initialized');

				// Initialize auto-watch manager
				if (!recoveryShell()?.isFatal()) await initAutoWatch();
			})().catch(() => {
				/* Optional services do not fail startup. */
			});

		// Save cache on window close (force flush, even if not dirty)
		const saveCacheSync = async () => {
			if (isAppRefreshing()) return;
			// Flush pending bookmark/group writes before the page goes away
			// (best-effort in beforeunload; saves already report failures via llog).
			await Promise.all([flushBookmarks(), flushBookmarkGroups()]).catch(() => {});
			try {
				await saveCacheToStorage(true); // Force save
				logger.info('app', 'cache', 'Cache flushed on close');
			} catch (err: any) {
				logger.error('app', 'cache', 'Cache flush failed', { error: err });
			}
		};

		// Hook 1: beforeunload (browser/Tauri)
		window.addEventListener('beforeunload', saveCacheSync);

		// Hook 2: pagehide (more reliable on some browsers)
		window.addEventListener('pagehide', saveCacheSync);

		// Hook 3: Tauri window close event (if in Tauri context)
		if (isTauriContext()) {
			import('@tauri-apps/api/event').then(({ listen }) => {
				listen('tauri://close-requested', saveCacheSync).then((unlisten) => {
					unlistenWindowClose = unlisten;
				});
			});
		}

		// Cleanup function
		return () => {
			window.removeEventListener('beforeunload', saveCacheSync);
			window.removeEventListener('pagehide', saveCacheSync);
			if (unlistenWindowClose) {
				unlistenWindowClose();
			}
		};
	});

	let appReady = $state(false);
	let showErrorReportDialog = $state(false);
	let errorReportSummary = $state('');
	let errorReportDetails = $state('');
	const minimalMode = recoveryShell()?.minimalMode === true;
	$effect(() => {
		if ($appLocale) recoveryShell()?.setLocale?.($appLocale);
	});
	let fatalHandled = false;
	let destroyed = false;
	// The real crash cause for the report; the shell keeps a bounded copy until the detailed snapshot replaces it.
	let fatalCause: unknown = null;

	function openRuntimeReport(summary: string, details: string): void {
		if (recoveryShell()?.isFatal() || showErrorReportDialog) return;
		errorReportSummary = summary;
		errorReportDetails = details;
		showErrorReportDialog = true;
	}

	function handleFatalRecovery(): void {
		if (fatalHandled) return;
		fatalHandled = true;
		showErrorReportDialog = false;
		closeErrorModal();
		operationManager.enterRecovery();
		const shell = recoveryShell();
		const policy = getDiagnosticPolicy();
		shell?.setPolicy({
			allowExport: policy.allowReport,
			allowPersist: policy.allowReport,
			allowComments: policy.allowDiagnostics,
			allowDetail: policy.allowDiagnostics,
			redactComment: (text) => redactText(text, 1024)
		});
		if (!policy.allowReport) return;
		try {
			const category = shell?.getCause()?.category;
			const snapshot = bugReporter.review(
				bugReporter.capture(fatalCause, {
					startup: category === 'startup' || category === 'watchdog',
					criticalResource: category === 'resource' || category === 'module',
					fatal: true
				})
			);
			shell?.setSnapshot(snapshot.json, { redactComment: (text) => redactText(text, 1024) });
			// Automatic local evidence and later actions share the same captured snapshot.
			void writeBundle(snapshot.json).then((result) => {
				const status = document.getElementById('recovery-status');
				if (status)
					status.textContent = result.ok
						? result.error
							? 'Report saved; cleanup of older local reports failed.'
							: 'Report saved locally in application data. Review it before exporting.'
						: 'Local save failed. Recovery, full-report copy and download remain available.';
			});
		} catch {
			/* Independent minimal fallback remains usable. */
		}
	}

	function showFatalErrorPage(cause: unknown): void {
		// FATAL: tmp - capture the raw cause before the report pipeline redacts it.
		// effect_update_depth_exceeded reports arrive WITHOUT firstCause.stack; these
		// lines put name/message/stack into .ai/bundles/llog.md for the next crash.
		try {
			const detail = cause as { name?: unknown; message?: unknown; stack?: unknown } | null;
			llog('FATAL', 'CAUSE', String(detail?.name ?? ''), String(detail?.message ?? '').slice(0, 300));
			llog('FATAL', 'STACK', '', String(detail?.stack ?? 'NO STACK').slice(0, 3000));
		} catch {
			/* diagnostics must never break the crash path */
		}
		fatalCause = cause;
		recoveryShell()?.fatal({
			category: classifyError(cause, { startup: !appReady, fatal: true }).category,
			error: cause
		});
		handleFatalRecovery();
	}

	function syncRecoveryPolicy(): void {
		const policy = getDiagnosticPolicy();
		recoveryShell()?.setPolicy({
			allowExport: policy.allowReport,
			allowPersist: policy.allowReport,
			allowComments: policy.allowDiagnostics,
			allowDetail: policy.allowDiagnostics,
			redactComment: (text) => redactText(text, 1024)
		});
	}

	$effect.pre(() => {
		const root = document.documentElement;
		root.style.setProperty('--app-font-family', $fontFamily);
		root.style.setProperty('--system-font-scale', String(getBaseFontSize($fontSize as FontSizeSetting) / getBaseFontSize('medium')));
	});

	logger.debug('app', 'init', 'APP.SVELTE INITIALIZING - Starting FilesUP app');
	logger.debug('app', 'init', 'APP COMPONENT CREATED - Now loading dependencies...');

	// Debug CSS tokens
	function debugCSSTokens() {
		const root = document.documentElement;
		const computedStyle = getComputedStyle(root);

		// Check if DaisyUI variables are working
		const daisyB1 = computedStyle.getPropertyValue('--b1').trim();
		const daisyB2 = computedStyle.getPropertyValue('--b2').trim();
		const daisyP = computedStyle.getPropertyValue('--p').trim();
		const daisyBc = computedStyle.getPropertyValue('--bc').trim();
		const daisyWa = computedStyle.getPropertyValue('--wa').trim();

		const isDaisyUIWorking =
			daisyB1 &&
			daisyB2 &&
			daisyP &&
			daisyBc &&
			!daisyB1.includes('NONE') &&
			!daisyB2.includes('NONE');

		logger.debug('app', 'css', 'DaisyUI Detection', {
			working: isDaisyUIWorking,
			'--b1': daisyB1 || 'NOT SET',
			'--b2': daisyB2 || 'NOT SET',
			'--p': daisyP || 'NOT SET',
			'--bc': daisyBc || 'NOT SET',
			'--wa': daisyWa || 'NOT SET'
		});

		// If DaisyUI is not working, use fallback values
		if (!isDaisyUIWorking) {
			console.warn('[App] DaisyUI variables not working, applying fallback CSS tokens');

			// Apply fallback CSS tokens directly to root
			const fallbackTokens = {
				'--row-bg': 'var(--fallback-row-bg)',
				'--row-hover-bg': 'var(--fallback-row-hover-bg)',
				'--row-selected-bg': 'var(--fallback-row-selected-bg)',
				'--row-selected-hover-bg': 'var(--fallback-row-selected-hover-bg)',
				'--row-focus-outline': 'var(--fallback-row-focus-outline)',
				'--row-focus-bg': 'var(--fallback-row-focus-bg)',
				'--row-focus-selected-bg': 'var(--fallback-row-focus-selected-bg)',
				'--icon-folder': 'var(--fallback-icon-folder)',
				'--icon-drive': 'var(--fallback-icon-drive)',
				'--icon-file': 'var(--fallback-icon-file)'
			};

			Object.entries(fallbackTokens).forEach(([key, value]) => {
				root.style.setProperty(key, value);
			});
		}

		// Debug current token values
		const tokenValues = {
			'--row-bg': computedStyle.getPropertyValue('--row-bg') || 'NOT SET',
			'--row-hover-bg': computedStyle.getPropertyValue('--row-hover-bg') || 'NOT SET',
			'--row-selected-bg': computedStyle.getPropertyValue('--row-selected-bg') || 'NOT SET',
			'--row-selected-hover-bg':
				computedStyle.getPropertyValue('--row-selected-hover-bg') || 'NOT SET',
			'--row-focus-outline': computedStyle.getPropertyValue('--row-focus-outline') || 'NOT SET',
			'--row-focus-selected-bg':
				computedStyle.getPropertyValue('--row-focus-selected-bg') || 'NOT SET',
			'--icon-folder': computedStyle.getPropertyValue('--icon-folder') || 'NOT SET',
			'--icon-drive': computedStyle.getPropertyValue('--icon-drive') || 'NOT SET',
			'--icon-file': computedStyle.getPropertyValue('--icon-file') || 'NOT SET',
			'Current theme': root.getAttribute('data-theme') || 'default',
			'Light theme check': root.getAttribute('data-theme') === 'light' ? 'YES ✅' : 'NO ❌',
			'Using fallback': !isDaisyUIWorking
		};

		logger.debug('app', 'css', 'CSS Token Values', tokenValues);

		// Also check if tree-item elements exist and have backgrounds
		const treeItems = document.querySelectorAll('.tree-item');
		logger.debug('app', 'css', `Found ${treeItems.length} .tree-item elements`);

		treeItems.forEach((item, index) => {
			if (index < 3) {
				// Only log first 3 to avoid spam
				const itemStyle = getComputedStyle(item);
				logger.debug('app', 'css', `Tree item ${index} style`, {
					element: item,
					backgroundColor: itemStyle.backgroundColor,
					classes: item.className,
					computedRowBg: itemStyle.getPropertyValue('--row-bg') || 'NOT SET',
					hasRedBorder: itemStyle.border.includes('red')
				});
			}
		});

		// Check focus indicators too
		const focusIndicators = document.querySelectorAll('.focus-indicator');
		logger.debug('app', 'css', `Found ${focusIndicators.length} .focus-indicator elements`);

		focusIndicators.forEach((item, index) => {
			if (index < 2) {
				// Only log first 2
				const itemStyle = getComputedStyle(item);
				logger.debug('app', 'css', `Focus indicator ${index} style`, {
					element: item,
					backgroundColor: itemStyle.backgroundColor,
					classes: item.className,
					computedRowBg: itemStyle.getPropertyValue('--row-bg') || 'NOT SET',
					hasOrangeBorder: itemStyle.border.includes('orange')
				});
			}
		});
	}

	import { guardAgainstDestroy } from '$lib/shared/tauriDestroyGuard';

	// Global error handlers using singleton pattern
	let errorHandlerBin: DisposableBin | null = null;

	// Error boundary: catch global errors
	onMount(async () => {
		errorHandlerBin = new DisposableBin();
		errorHandlerBin.add(onWindow('filesup:fatal', handleFatalRecovery, { ns: 'AppErrors' }));
		errorHandlerBin.add(
			onWindow('filesup:diagnostic-policy', syncRecoveryPolicy, { ns: 'AppErrors' })
		);
		const runtimeError = (cause: unknown) => {
			if (recoveryShell()?.isFatal()) return;
			const classified = classifyError(cause, { startup: !appReady });
			if (classified.expected) return;
			if (classified.fatal) showFatalErrorPage(cause);
			else
				openRuntimeReport(
					'Runtime error',
					'Diagnostic details are minimized by your privacy settings.'
				);
		};
		errorHandlerBin.add(
			onWindow(
				'error',
				(event) => {
					const errorEvent = event as ErrorEvent;
					if (errorEvent.message?.includes('ResizeObserver loop')) return;
					if (event.target !== window) return; // Resource capture belongs to the early shell.
					runtimeError(errorEvent.error);
				},
				{ ns: 'AppErrors' }
			)
		);
		errorHandlerBin.add(
			onWindow(
				'unhandledrejection',
				(event) => {
					runtimeError((event as PromiseRejectionEvent).reason);
				},
				{ ns: 'AppErrors' }
			)
		);
		recoveryShell()?.setSaveHandler((json) => writeBundle(json));
		if (recoveryShell()?.isFatal()) {
			handleFatalRecovery();
			return;
		}
		void prepareReportIdentity();
		perfMonitor.mark('onMount-start');
		guardAgainstDestroy(); // ⬅️ before i18n/settings/orchestratedStartup

		// Only log if startup is slow (>2s)
		const elapsed = performance.now();
		if (elapsed > 2000) {
			logger.info('app', 'onMount', '✓');
		}

		perfMonitor.start('total-init');
		perfMonitor.start('pre-i18n-overhead'); // Track time before i18n

		try {
			// ✅ Phase 1: Wait for i18n readiness (blocking)
			logger.debug('app', 'i18n', 'Waiting for i18n system initialization...');
			perfMonitor.end('pre-i18n-overhead');
			perfMonitor.start('i18n-init');
			await i18nReady;
			perfMonitor.end('i18n-init');
			logger.debug('app', 'i18n', 'I18N READY');

			perfMonitor.start('overhead-i18n-to-settings'); // Track gap

			// ✅ Phase 2: Initialize settings early (soft error)
			logger.debug('app', 'settings', 'Initializing settings...');
			perfMonitor.end('overhead-i18n-to-settings');
			perfMonitor.start('settings-init');
			try {
				await initializeSettings();
				perfMonitor.end('settings-init', { success: true });
				logger.debug('app', 'settings', 'SETTINGS READY');
			} catch (settingsError) {
				perfMonitor.end('settings-init', { success: false, error: String(settingsError) });
				logger.error('app', 'settings', 'Settings failed, using defaults', {
					error: settingsError
				});
				// Continue - don't block app startup for settings
			}

			// Optional module preload is skipped in minimal recovery mode.
			// 🔍 SEARCH: module settings parallel boot load
			const tabPreferencesReady = minimalMode ? Promise.resolve() : restoreTabPreferences();
			if (!minimalMode)
				void Promise.all([
					coreModule.loadSettings(),
					coreModule.loadSession(),
					folderTree.loadSettings(),
					drawing.loadSettings(),
					preview.loadSettings()
				]).catch(() => {
					/* module settings failures are non-fatal */
				});

			perfMonitor.start('overhead-settings-to-boot'); // Track gap

			// ✅ Phase 3: Orchestrated startup sequence (prevents race conditions)
			if (isTauriContext() && !minimalMode) {
				logger.debug('app', 'boot', 'Starting orchestrated boot...');
				perfMonitor.end('overhead-settings-to-boot');
				perfMonitor.start('orchestrated-boot');
				await orchestratedStartup({
					timeoutMs: 30000 // 30s timeout for full boot sequence
				});
				perfMonitor.end('orchestrated-boot');
				logger.debug('app', 'boot', 'Orchestrated boot complete');
			} else {
				logger.debug('app', 'boot', 'Web mode - skipping Tauri orchestration');
				perfMonitor.end('overhead-settings-to-boot');
				perfMonitor.mark('web-mode-skip-boot');
			}

			perfMonitor.start('overhead-boot-to-render'); // Track final overhead before app is ready

			await tabPreferencesReady;
			if (destroyed || recoveryShell()?.isFatal()) return;
			appReady = true;
			await tick();
			if (destroyed || recoveryShell()?.isFatal()) return;
			recoveryShell()?.successfulBoot();
			perfMonitor.end('overhead-boot-to-render');
			perfMonitor.end('total-init');
			(window as any).llog?.('App', 'READY', '', 'app ready');
			perfMonitor.mark('app-ready');
			logger.info('app', 'ready', '✓');

			// ✅ Phase 4: Background loading (delayed, non-blocking)
			if (!minimalMode)
				setTimeout(() => {
					if (destroyed || recoveryShell()?.isFatal()) return;
					logger.debug('app', 'background', 'Starting deferred cache load...');
					perfMonitor.start('background-cache-load');
					loadCacheFromStorage()
						.then(() => {
							perfMonitor.end('background-cache-load', { success: true });
							logger.info('app', 'cache', '✓');
						})
						.catch((cacheError) => {
							perfMonitor.end('background-cache-load', { success: false });
							logger.error('app', 'cache', 'Cache load failed', { error: cacheError });
						});
				}, 2000);

			// Print performance summary after initialization
			setTimeout(() => perfMonitor.printSummary(), 500);
		} catch (cause) {
			showFatalErrorPage(cause);
		}
	});

	// onDestroy must be called during component initialization, not inside onMount
	onDestroy(() => {
		destroyed = true;
		if (!isAppRefreshing()) {
			// Force save cache (final flush as backup) - note: async in destroy may not complete
			saveCacheToStorage(true).catch((err: any) => {
				logger.error('app', 'cache', 'Destroy cache flush failed', { error: err });
			});
			logger.info('app', 'cache', 'Cache save initiated on destroy');
		}

		if (errorHandlerBin) {
			errorHandlerBin.dispose();
		}
	});
</script>

{#if !appReady || $i18nLoading}
	<div class="loading-screen flex items-center justify-center h-screen bg-base-100">
		<div class="text-center">
			<div class="loading loading-spinner loading-lg text-primary mb-4"></div>
			<p class="text-base-content">{$uiText("ui.app.initializing_filesup" /* Initializing FilesUP... */, "Initializing FilesUP...")}</p>
			{#if $i18nLoading}
				<p class="text-base-content/70 text-sm mt-2">{$uiText("ui.app.loading_language_support" /* Loading language support... */, "Loading language support...")}</p>
			{/if}
		</div>
	</div>
{:else if minimalMode}
	<main class="min-h-screen bg-base-100 p-8 overflow-auto">
		<h1 class="text-xl font-bold">{$uiText("ui.app.minimal_recovery_mode" /* Minimal recovery mode */, "Minimal recovery mode")}</h1>
		<p class="my-4">
			{$uiText("ui.app.panels_session_restore_watchers_module_preloads_and_ba" /* Panels, session restore, watchers, module preloads and background cache loading are disabled for this launch. Your saved settings and files are preserved. */, "Panels, session restore, watchers, module preloads and background cache loading are disabled for this launch. Your saved settings and files are preserved.")}
		</p>
		<button class="btn btn-primary" onclick={() => window.location.reload()}
			>{$uiText("ui.app.restart_normally" /* Restart normally */, "Restart normally")}</button
		>
		<button class="btn" onclick={() => openRuntimeReport('Recovery report', '')}
			>{$uiText("ui.app.review_diagnostics" /* Review diagnostics */, "Review diagnostics")}</button
		>
	</main>
{:else}
	<svelte:boundary onerror={(cause) => showFatalErrorPage(cause)}>
		<AppLayout />
		<Toast />
		<ToastCenter />
		<SnackbarHost />
		<DeleteSnackbar />
		<PasteSnackbar />
		<PasteSnackbarP3 />
		<SingleConflictDialog />
		<ErrorModal />
		<ClipboardUpdateModal />
	</svelte:boundary>
{/if}

<ErrorReportDialog
	bind:open={showErrorReportDialog}
	errorSummary={errorReportSummary}
	errorDetails={errorReportDetails}
/>

<Toaster />
