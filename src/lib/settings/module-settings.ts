/**
 * FILE: src/lib/settings/module-settings.ts
 * USED BY: registry.ts, all module-level stores/services
 * PURPOSE: Factory that creates per-module settings + session handles backed by
 *          Tauri commands load/save_module_settings and load/save_module_session.
 *          Settings = stable prefs (immediate write). Session = dynamic last-state (debounced 500ms).
 * TRIGGER: Called once per module in registry.ts at import time.
 * EVENT FLOW: loadSettings() → waitTauriReady → invoke load_module_settings → merge with defaults → cache
 *             saveSettings(patch) → await successful load → serialize → invoke save_module_settings
 *             loadSession() → waitTauriReady → invoke load_module_session → merge with defaults → cache
 *             saveSession(patch) → debounce 500ms → serialize → invoke save_module_session
 * FUNCTIONS: createModuleSettings
 * CRITICAL: A failed load NEVER caches defaults (caller keeps in-memory state and the
 *           next call retries) — caching defaults here is how saved data got wiped.
 *           Saves are serialized per module and blocked until a load succeeds, so a
 *           write can never persist defaults/patches over an unread file.
 */

import { waitTauriReady } from '$lib/shared/tauriReady';
import { llog } from '$lib/system/logging/llog';

export interface ModuleSettingsHandle<
	S extends Record<string, unknown>,
	T extends Record<string, unknown>
> {
	loadSettings(): Promise<S>;
	saveSettings(patch: Partial<S>): Promise<void>;
	resetSettings(): Promise<void>;
	loadSession(): Promise<T>;
	/** Fire-and-forget with 500ms debounce — safe to call on every state change */
	saveSession(patch: Partial<T>): void;
	flushSession(patch?: Partial<T>): Promise<void>;
}

export function createModuleSettings<
	S extends Record<string, unknown>,
	T extends Record<string, unknown>
>(module: string, defaultSettings: S, defaultSession: T): ModuleSettingsHandle<S, T> {
	let settingsCache: S | null = null;
	let settingsLoad: Promise<S> | null = null; // in-flight load; cleared on failure so the next call retries
	let settingsSaveChain: Promise<void> = Promise.resolve(); // serializes writes, never rejects
	let sessionCache: T | null = null;
	let sessionLoad: Promise<T> | null = null;
	let sessionSaveChain: Promise<void> = Promise.resolve(); // serializes writes, never rejects
	let debounceTimer: ReturnType<typeof setTimeout> | null = null;
	let pendingSessionPatch: Partial<T> | undefined;
	const coreWrite = module === 'core';
	const p2Of = (data: unknown) =>
		String((data as { sessionState?: { panels?: { P2?: { currentFolder?: string } } } } | null)?.sessionState?.panels?.P2?.currentFolder ?? '');

	const handle: ModuleSettingsHandle<S, T> = {
		async loadSettings(): Promise<S> {
			// 🔍 SEARCH: "module-loadSettings-cache" - cache-first; disk only on first call per session
			if (settingsCache) return settingsCache;
			if (!settingsLoad) {
				settingsLoad = (async () => {
					// Wait for the Tauri bridge before touching disk — invoking too early
					// throws and must not poison the cache with defaults.
					const bridge = await waitTauriReady();
					const raw = (await bridge.invoke('load_module_settings', {
						module
					})) as Record<string, unknown> | null;
					settingsCache =
						raw && typeof raw === 'object'
							? ({ ...defaultSettings, ...raw } as S)
							: ({ ...defaultSettings } as S);
					return settingsCache;
				})().catch((e: unknown) => {
					// Failed load: never cache defaults; clear so the next call retries.
					llog('MSET', 'load-failed', module, String(e).slice(0, 120));
					settingsLoad = null;
					throw e;
				});
			}
			return settingsLoad;
		},

		async saveSettings(patch: Partial<S>): Promise<void> {
			// 🔍 SEARCH: "module-saveSettings" - serialized immediate write; merges against cache
			// Writes are blocked until the load succeeds: merging a patch onto an
			// unloaded cache would persist defaults over real data.
			const attempt = async () => {
				const current = await handle.loadSettings();
				settingsCache = { ...current, ...patch } as S;
				await bridgeInvoke('save_module_settings', { module, data: settingsCache });
			};
			const run = settingsSaveChain.then(attempt);
			settingsSaveChain = run.catch((e: unknown) => {
				llog('MSET', 'save-failed', module, String(e).slice(0, 120));
			});
			return run;
		},

		async resetSettings(): Promise<void> {
			const attempt = async () => {
				await bridgeInvoke('reset_module_settings', { module });
				settingsCache = { ...defaultSettings } as S;
			};
			const run = settingsSaveChain.then(attempt);
			settingsSaveChain = run.catch((e: unknown) => {
				llog('MSET', 'reset-failed', module, String(e).slice(0, 120));
			});
			return run;
		},

		async loadSession(): Promise<T> {
			// 🔍 SEARCH: "module-loadSession-cache" - cache-first; disk only on first call
			if (sessionCache) return sessionCache;
			if (!sessionLoad) {
				sessionLoad = (async () => {
					const bridge = await waitTauriReady();
					const raw = (await bridge.invoke('load_module_session', {
						module
					})) as Record<string, unknown> | null;
					sessionCache =
						raw && typeof raw === 'object'
							? ({ ...defaultSession, ...raw } as T)
							: ({ ...defaultSession } as T);
					return sessionCache;
				})().catch((e: unknown) => {
					// Failed load: never cache defaults; clear so the next call retries.
					llog('MSET', 'session-load-failed', module, String(e).slice(0, 120));
					sessionLoad = null;
					throw e;
				});
			}
			return sessionLoad;
		},

		saveSession(patch: Partial<T>): void {
			pendingSessionPatch = { ...pendingSessionPatch, ...patch };
			if (coreWrite) llog('SES', 'TMWQ', p2Of(patch), 'core-session write queued (500ms debounce)');
			if (debounceTimer !== null) clearTimeout(debounceTimer);
			debounceTimer = setTimeout(() => {
				debounceTimer = null;
				void handle.flushSession().catch(() => { /* logged by the write queue */ });
			}, 500);
		},

		flushSession(patch?: Partial<T>): Promise<void> {
			if (debounceTimer !== null) {
				clearTimeout(debounceTimer);
				debounceTimer = null;
			}
			const updates = patch ? { ...pendingSessionPatch, ...patch } : pendingSessionPatch;
			pendingSessionPatch = undefined;
			if (!updates) return sessionSaveChain;

			const run = sessionSaveChain.then(async () => {
				const current = await handle.loadSession();
				const next = { ...current, ...updates } as T;
				await bridgeInvoke('save_module_session', { module, data: next });
				sessionCache = next;
			});
			sessionSaveChain = run.then(
				() => {
					if (coreWrite) llog('SES', 'TMWK', p2Of(sessionCache), 'core-session written');
				},
				(e: unknown) => {
					if (coreWrite)
						llog('SES', 'TMWE', p2Of(updates), `core-session write FAILED: ${String(e).slice(0, 120)}`);
					llog('MSET', 'session-save-failed', module, String(e).slice(0, 120));
				}
			);
			return run;
		}
	};

	// Bridge-gated invoke: same args as $lib/tauri/ipc but waits for the Tauri bridge,
	// so imports-time loads can't fire before the runtime is initialized.
	async function bridgeInvoke(cmd: string, args: Record<string, unknown>): Promise<unknown> {
		const bridge = await waitTauriReady();
		return bridge.invoke(cmd, args);
	}

	return handle;
}
