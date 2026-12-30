export const categoryInfo = {
	temporary: {
		labelKey: 'system.windows_temporary_files' /* Windows temporary files */, icon: '⊞', defaultSelected: true,
		aboutKey: 'system.temporary_files_in_your_windows_user_profile_that_have_been_unchan' /* Temporary files in your Windows user profile that have been unchanged for at least 24 hours. */,
		effectKey: 'system.windows_and_apps_can_recreate_temporary_files_as_needed_open_files' /* Windows and apps can recreate temporary files as needed. Open files and FilesUp recovery folders are skipped. */
	},
	'chrome-cache': {
		labelKey: 'system.chrome_cache' /* Chrome cache */, icon: '🌐', defaultSelected: true,
		aboutKey: 'system.chrome_saves_website_files_and_compiled_code_to_load_pages_faster' /* Chrome saves website files and compiled code to load pages faster. The scan checks cache folders in local Chrome profiles. */,
		effectKey: 'system.some_pages_may_load_more_slowly_on_your_next_visit_chrome_rebuilds' /* Some pages may load more slowly on your next visit. Chrome rebuilds its cache as you browse. */,
		preservedKey: 'system.your_passwords_bookmarks_history_and_cookies_stay_intact' /* Your passwords, bookmarks, history and cookies stay intact. */
	},
	'app-cache': {
		labelKey: 'system.app_cache' /* App cache */, icon: '▦', defaultSelected: true,
		aboutKey: 'system.windows_stores_compiled_direct3d_shaders_in_your_user_profile_for' /* Windows stores compiled Direct3D shaders in your user profile for games and other graphics apps. */,
		effectKey: 'system.apps_may_take_longer_to_load_while_windows_rebuilds_the_shader_cac' /* Apps may take longer to load while Windows rebuilds the shader cache. */
	},
	'recycle-bin': {
		labelKey: 'system.recycle_bin' /* Recycle Bin */, icon: '♻️', defaultSelected: false,
		aboutKey: 'system.files_in_the_recycle_bin_on_the_windows_system_drive' /* Files in the Recycle Bin on the Windows system drive. */,
		effectKey: 'system.emptying_the_recycle_bin_permanently_removes_these_items_review_an' /* Emptying the Recycle Bin permanently removes these items. Review anything you may want to restore. */
	},
	downloads: {
		labelKey: 'system.downloads' /* Downloads */, icon: '📥', defaultSelected: false,
		aboutKey: 'system.files_in_your_windows_downloads_folder' /* Files in your Windows Downloads folder. */,
		effectKey: 'system.open_the_folder_to_review_and_choose_individual_files_to_remove' /* Open the folder to review and choose individual files to remove. */
	},
	'browser-history': {
		labelKey: 'system.browser_history' /* Browser history */, icon: '🕒', defaultSelected: false,
		aboutKey: 'system.local_chrome_databases_that_store_your_browsing_history' /* Local Chrome databases that store your browsing history. */,
		effectKey: 'system.removing_browsing_history_clears_the_record_of_visited_websites_us' /* Removing browsing history clears the record of visited websites. Use Chrome’s browsing data controls to choose what to clear. */
	},
	cookies: {
		labelKey: 'system.cookies_and_site_data' /* Cookies and site data */, icon: '🍪', defaultSelected: false,
		aboutKey: 'system.local_chrome_cookie_databases_and_website_storage_for_sign_ins_pre' /* Local Chrome cookie databases and website storage for sign-ins, preferences and offline browsing. */,
		effectKey: 'system.clearing_cookies_can_sign_you_out_of_websites_use_chrome_s_browsin' /* Clearing cookies can sign you out of websites. Use Chrome’s browsing data controls to choose what to clear. */
	}
} satisfies Record<string, {
	labelKey: string;
	icon: string;
	defaultSelected: boolean;
	aboutKey: string;
	effectKey: string;
	preservedKey?: string;
}>;

export type CleanupCategory = keyof typeof categoryInfo;

export interface CleanupRow {
	id: CleanupCategory;
	bytes: number;
	items: number;
	skipped: number;
	available: boolean;
	canClean: boolean;
	locations: string[];
}

export interface CleanupScan {
	scanId: string;
	systemDrive: string | null;
	categories: CleanupRow[];
}

export interface CleanupReport {
	removedBytes: number;
	removedItems: number;
	skippedItems: number;
}
