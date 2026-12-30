import type { SystemToolView } from './disk-usage-model';

export type SystemToolId = Exclude<SystemToolView, 'quick-scan' | 'recent-changes' | null>;

export const systemTools = [
	{ id: 'free-up-disk', icon: 'cleanup', titleKey: 'free_up_disk' /* Free Up Disk */, descriptionKey: 'system.clear_temporary_files_and_caches' /* Clear temporary files and caches. */ },
	{ id: 'disk-analyzer', icon: 'storage', titleKey: 'disk_analyzer' /* Disk Analyzer */, descriptionKey: 'system.see_what_s_using_disk_space' /* See what’s using disk space. */ },
	{ id: 'browser-privacy', icon: 'privacy', titleKey: 'browser_privacy' /* Browser Privacy */, descriptionKey: 'system.manage_cookies_and_browsing_data' /* Manage cookies and browsing data. */ },
	{ id: 'startup-apps', icon: 'startup', titleKey: 'startup_apps' /* Startup Apps */, descriptionKey: 'system.choose_what_starts_with_windows' /* Choose what starts with Windows. */ },
	{ id: 'installed-apps', icon: 'apps', titleKey: 'installed_apps' /* Installed Apps */, descriptionKey: 'system.update_or_uninstall_apps' /* Update or uninstall apps. */ },
	{ id: 'duplicate-files', icon: 'duplicates', titleKey: 'duplicate_files' /* Duplicate Files */, descriptionKey: 'system.find_identical_copies' /* Find identical copies. */ }
] as const satisfies readonly { id: SystemToolId; icon: string; titleKey: string; descriptionKey: string }[];
