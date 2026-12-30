import { uiMessage } from '$lib/features/languages/i18n';

type Translate = (key: string, options: { values: Record<string, string> }) => string;

// Match the English strings returned by existing native builds and stored in older reports.
const messages = new Map<string, string>([
	["Path does not exist", "errors.native.path_does_not_exist"], /* Path does not exist */
	["Path is not a directory", "errors.native.path_is_not_a_directory"], /* Path is not a directory */
	["File not found", "errors.not_found"], /* File not found */
	["Folder does not exist", "errors.native.folder_does_not_exist"], /* Folder does not exist */
	["Invalid path", "errors.native.invalid_path"], /* Invalid path */
	["Path contains a null character", "errors.native.path_contains_a_null_character"], /* Path contains a null character */
	["Source folder not found", "errors.native.source_folder_not_found"], /* Source folder not found */
	["Source path is not a directory", "errors.native.source_path_is_not_a_directory"], /* Source path is not a directory */
	["Source not found", "errors.native.source_not_found"], /* Source not found */
	["Permission denied", "errors.native.permission_denied"], /* Permission denied */
	["Target already exists", "errors.native.target_already_exists"], /* Target already exists */
	["Invalid input", "errors.native.invalid_input"], /* Invalid input */
	["Could not determine path to open", "errors.native.could_not_determine_path_to_open"], /* Could not determine path to open */
	["Could not determine folder path", "errors.native.could_not_determine_folder_path"], /* Could not determine folder path */
	["Could not open the folder", "errors.native.could_not_open_the_folder"], /* Could not open the folder */
	["Failed to get app data directory", "errors.native.failed_to_get_app_data_directory"], /* Failed to get app data directory */
	["Could not determine the home folder", "errors.native.could_not_determine_the_home_folder"], /* Could not determine the home folder */
	["Unable to determine home directory", "errors.native.unable_to_determine_home_directory"], /* Unable to determine home directory */
	["Invalid URL", "errors.native.invalid_url"], /* Invalid URL */
	["Only https:// URLs are allowed", "errors.native.only_https_urls_are_allowed"], /* Only https:// URLs are allowed */
	["Three-way comparison not yet implemented", "errors.native.three_way_comparison_not_yet_implemented"], /* Three-way comparison not yet implemented */
	["credential not found — set password first", "errors.native.credential_not_found_set_password_first"], /* credential not found — set password first */
	["enumeration timeout", "errors.native.enumeration_timeout"], /* enumeration timeout */
	["Could not find a suitable handler for this file", "errors.native.could_not_find_a_suitable_handler_for_this_file"], /* Could not find a suitable handler for this file */
	['Another browser privacy operation is still running.', 'system.native.browser_busy'], // Another browser privacy operation is still running.
	['The selected browser profile is no longer available.', 'system.native.browser_profile_missing'], // The selected browser profile is no longer available.
	['This scan has expired. Scan again before clearing the browser cache.', 'system.native.browser_scan_expired'], // This scan has expired. Scan again before clearing the browser cache.
	['The browser is no longer available.', 'system.native.browser_missing'], // The browser is no longer available.
	['Windows disk capacity could not be checked.', 'system.native.disk_capacity_failed'], // Windows disk capacity could not be checked.
	['Some startup sources could not be checked. The previous startup snapshot was kept.', 'system.native.startup_snapshot_kept'], // Some startup sources could not be checked. The previous startup snapshot was kept.
	['Some installed apps could not be checked. The previous app snapshot was kept.', 'system.native.app_snapshot_kept'], // Some installed apps could not be checked. The previous app snapshot was kept.
	['Another disk cleanup operation is still running.', 'system.native.cleanup_busy'], // Another disk cleanup operation is still running.
	['This scan has expired. Scan again to review the current files.', 'system.native.cleanup_scan_expired'], // This scan has expired. Scan again to review the current files.
	['Select categories with files from the current scan.', 'system.native.cleanup_categories_required'], // Select categories with files from the current scan.
	['Could not identify the Windows system drive.', 'system.native.windows_drive_unknown'], // Could not identify the Windows system drive.
	['Another Disk Analyzer scan is still running.', 'system.native.disk_scan_busy'], // Another Disk Analyzer scan is still running.
	['Choose at least one readable folder on a local drive.', 'system.native.duplicate_folder_required'], // Choose at least one readable folder on a local drive.
	['No readable Downloads, Documents, or Pictures folders were found.', 'system.native.duplicate_default_folders_missing'], // No readable Downloads, Documents, or Pictures folders were found.
	['Select at least one copy to recycle.', 'system.native.duplicate_copy_required'], // Select at least one copy to recycle.
	['Scan again to refresh the duplicate groups.', 'system.native.duplicate_scan_stale'], // Scan again to refresh the duplicate groups.
	['Choose one copy to keep in each selected group.', 'system.native.duplicate_keep_required'], // Choose one copy to keep in each selected group.
	['The copy marked Keep must stay in its original location.', 'system.native.duplicate_keep_location'], // The copy marked Keep must stay in its original location.
	['The copies no longer have identical contents.', 'system.native.duplicate_contents_changed'], // The copies no longer have identical contents.
	['The copy marked Keep is missing, locked, or changed.', 'system.native.duplicate_kept_copy_changed'], // The copy marked Keep is missing, locked, or changed.
	['Scan again to review the current copies.', 'system.native.duplicate_review_again'], // Scan again to review the current copies.
	['Another Installed Apps operation is still running.', 'system.native.installed_apps_busy'], // Another Installed Apps operation is still running.
	['WinGet is unavailable on this PC.', 'system.native.winget_unavailable'], // WinGet is unavailable on this PC.
	['Scan the installed apps again.', 'system.native.installed_scan_stale'], // Scan the installed apps again.
	['The selected application was not found.', 'system.native.installed_app_missing'], // The selected application was not found.
	['Windows marks this application as non-removable.', 'system.native.installed_app_protected'], // Windows marks this application as non-removable.
	['WinGet could not verify this application.', 'system.native.winget_match_failed'], // WinGet could not verify this application.
	['This application does not have a registered website.', 'system.native.installed_site_missing'], // This application does not have a registered website.
	['Windows cannot display this path.', 'system.native.recycle_path_unsupported'], // Windows cannot display this path.
	['Windows could not move the file to the Recycle Bin.', 'system.native.recycle_failed'], // Windows could not move the file to the Recycle Bin.
	['Windows did not confirm that the file was moved.', 'system.native.recycle_unconfirmed'], // Windows did not confirm that the file was moved.
	['FilesUp startup action history could not be read.', 'system.native.startup_action_history_unreadable'], // FilesUp startup action history could not be read.
	['Recent Changes could not save this refresh.', 'system.native.recent_refresh_unsaved'], // Recent Changes could not save this refresh.
	['Recent Changes is already refreshing.', 'system.native.recent_refresh_busy'], // Recent Changes is already refreshing.
	['Missing history folder', 'system.native.startup_history_folder_missing'], // Missing history folder
	['Could not read the current user\'s packaged applications.', 'system.native.packaged_inventory_unreadable'], // Could not read the current user's packaged applications.
	['This system tool is available on Windows.', 'system.native.windows_tool_only'], // This system tool is available on Windows.
	['Browser cleanup shortcuts are available on Windows.', 'system.native.windows_browser_cleanup_only'], // Browser cleanup shortcuts are available on Windows.
	['Windows policy manages this packaged startup task.', 'system.native.startup_policy'], // Windows policy manages this packaged startup task.
	['Windows did not confirm the packaged startup setting. Review the refreshed entry.', 'system.native.startup_packaged_unconfirmed'], // Windows did not confirm the packaged startup setting. Review the refreshed entry.
	['Windows could not read the sign-in setting.', 'system.native.startup_sign_in_unreadable'], // Windows could not read the sign-in setting.
	['Windows reported an unrecognized sign-in setting for this entry.', 'system.native.startup_sign_in_unknown'], // Windows reported an unrecognized sign-in setting for this entry.
	['The sign-in setting changed. Refresh the startup list.', 'system.native.startup_sign_in_changed'], // The sign-in setting changed. Refresh the startup list.
	['Windows did not confirm the sign-in setting. Refresh the startup list.', 'system.native.startup_sign_in_unconfirmed'], // Windows did not confirm the sign-in setting. Refresh the startup list.
	['This startup entry is too long to send for Windows administrator approval.', 'system.native.startup_approval_too_long'], // This startup entry is too long to send for Windows administrator approval.
	['Invalid all-users startup request.', 'system.native.startup_request_invalid'], // Invalid all-users startup request.
	['Windows administrator approval for this startup change expired.', 'system.native.startup_approval_expired'], // Windows administrator approval for this startup change expired.
	['Another Windows administrator request is in progress.', 'system.native.startup_admin_busy'], // Another Windows administrator request is in progress.
	['The Windows startup helper did not receive authorization.', 'system.native.startup_authorization_denied'], // The Windows startup helper did not receive authorization.
	['Windows returned an invalid startup report size.', 'system.native.startup_report_invalid'], // Windows returned an invalid startup report size.
	['Windows administrator approval was canceled.', 'system.native.startup_approval_canceled'], // Windows administrator approval was canceled.
	['Windows did not return a handle for the startup reader.', 'system.native.startup_reader_no_handle'], // Windows did not return a handle for the startup reader.
	['Could not identify the Windows startup reader.', 'system.native.startup_reader_unidentified'], // Could not identify the Windows startup reader.
	['The Windows startup reader exited before it could return a report.', 'system.native.startup_reader_exited'], // The Windows startup reader exited before it could return a report.
	['The Windows startup reader did not connect in time.', 'system.native.startup_reader_timeout'], // The Windows startup reader did not connect in time.
	['The Windows startup report timed out.', 'system.native.startup_report_timeout'], // The Windows startup report timed out.
	['The startup report connection belongs to another process.', 'system.native.startup_connection_mismatch'], // The startup report connection belongs to another process.
	['The startup setting change was not authorized.', 'system.native.startup_change_unauthorized'], // The startup setting change was not authorized.
	['The Windows startup report is too large.', 'system.native.startup_report_too_large'], // The Windows startup report is too large.
	['Windows denied the startup reader access to its reports.', 'system.native.startup_reports_denied'], // Windows denied the startup reader access to its reports.
	['Windows has no readable startup reports for this account.', 'system.native.startup_reports_unreadable'], // Windows has no readable startup reports for this account.
	['Startup app data is unavailable on this platform.', 'system.native.startup_unavailable'], // Startup app data is unavailable on this platform.
	['Windows startup impact is unavailable on this platform.', 'system.native.startup_impact_unavailable'], // Windows startup impact is unavailable on this platform.
	['Startup apps are managed on Windows.', 'system.native.startup_windows_only'], // Startup apps are managed on Windows.
	['Invalid packaged startup task.', 'system.native.startup_package_invalid'], // Invalid packaged startup task.
	['This packaged startup task is no longer registered.', 'system.native.startup_package_missing'], // This packaged startup task is no longer registered.
	['This startup entry changed. Review the refreshed entry before changing its setting.', 'system.native.startup_entry_stale'], // This startup entry changed. Review the refreshed entry before changing its setting.
	['Windows does not expose a writable user setting for this packaged startup task.', 'system.native.startup_package_readonly'], // Windows does not expose a writable user setting for this packaged startup task.
	['Could not locate the Windows system directory.', 'system.native.startup_windows_directory_missing'], // Could not locate the Windows system directory.
	['This startup item is no longer in the Startup folder.', 'system.native.startup_folder_item_missing'], // This startup item is no longer in the Startup folder.
	['This startup entry is no longer supported.', 'system.native.startup_entry_unsupported'], // This startup entry is no longer supported.
	['Windows did not confirm the all-users startup setting. Refresh the startup list.', 'system.native.startup_machine_unconfirmed'], // Windows did not confirm the all-users startup setting. Refresh the startup list.
	['This startup source is read-only in FilesUp.', 'system.native.startup_source_readonly'], // This startup source is read-only in FilesUp.
	['Invalid startup entry name.', 'system.native.startup_entry_name_invalid'], // Invalid startup entry name.
	['The 32-bit startup registry is unavailable.', 'system.native.startup_registry_missing'], // The 32-bit startup registry is unavailable.
	['This startup item is no longer a file.', 'system.native.startup_item_not_file'], // This startup item is no longer a file.
	['Administrator approval only applies to all-users startup entries.', 'system.native.startup_admin_all_users'], // Administrator approval only applies to all-users startup entries.
	['This startup entry changed while Windows requested approval. Refresh and try again.', 'system.native.startup_changed_during_approval'], // This startup entry changed while Windows requested approval. Refresh and try again.
	['Enter an app name between 1 and 120 characters.', 'system.native.startup_name_length'], // Enter an app name between 1 and 120 characters.
	['Choose an existing local Windows executable (.exe).', 'system.native.startup_local_exe_required'], // Choose an existing local Windows executable (.exe).
	['The executable path is too long for a Windows Run entry.', 'system.native.startup_path_too_long'], // The executable path is too long for a Windows Run entry.
	['A startup entry already uses this name. Choose a different name.', 'system.native.startup_name_taken'], // A startup entry already uses this name. Choose a different name.
	['macOS login and background item data is unavailable.', 'system.native.macos_startup_unavailable'], // macOS login and background item data is unavailable.
	['WinGet update check timed out.', 'system.native.winget_timeout'], // WinGet update check timed out.
	['WinGet returned too much application data.', 'system.native.winget_data_overflow'], // WinGet returned too much application data.
	['Could not verify the Windows Package Manager source.', 'system.native.winget_source_unverified'], // Could not verify the Windows Package Manager source.
	['The default trusted WinGet source is unavailable.', 'system.native.winget_source_unavailable'], // The default trusted WinGet source is unavailable.
	['This WinGet version did not return a recognizable package inventory.', 'system.native.winget_inventory_unrecognized'], // This WinGet version did not return a recognizable package inventory.
	['This installed package changed since the scan. Scan again before continuing.', 'system.native.winget_package_changed'], // This installed package changed since the scan. Scan again before continuing.
	['No verified update is available for this application.', 'system.native.winget_no_update'], // No verified update is available for this application.
	['Enabled', 'system.enabled'], // Enabled
	['Disabled', 'system.disabled'], // Disabled
]);

const templates: [string, string][] = [
	["Path does not exist: {path}", "errors.native.path_does_not_exist_2"], /* Path does not exist: {path} */
	["File does not exist: {path}", "errors.native.file_does_not_exist"], /* File does not exist: {path} */
	["Failed to get metadata: {detail}", "errors.native.failed_to_get_metadata"], /* Failed to get metadata: {detail} */
	["Failed to open file: {detail}", "errors.native.failed_to_open_file"], /* Failed to open file: {detail} */
	["Could not open folder: {detail}", "errors.native.could_not_open_folder"], /* Could not open folder: {detail} */
	["Failed read_dir: {detail}", "errors.native.failed_read_dir"], /* Failed read_dir: {detail} */
	["Failed to resolve {source}: {detail}", "errors.native.failed_to_resolve"], /* Failed to resolve {source}: {detail} */
	["IO error: {detail}", "errors.native.io_error"], /* IO error: {detail} */
	["Windows could not open the item ({detail})", "errors.native.windows_could_not_open_the_item"], /* Windows could not open the item ({detail}) */
	["Directory does not exist: {path}", "errors.native.directory_does_not_exist"], /* Directory does not exist: {path} */
	["Failed to create storage directory: {detail}", "errors.native.failed_to_create_storage_directory"], /* Failed to create storage directory: {detail} */
	["SHFileOperation failed: code {value1}, aborted: {value2}", "errors.native.shfileoperation_failed_code_aborted"], /* SHFileOperation failed: code {value1}, aborted: {value2} */
	["Invalid glob '{value1}': {detail}", "errors.native.invalid_glob"], /* Invalid glob '{value1}': {detail} */
	["Rules cannot be compiled: {detail}", "errors.native.rules_cannot_be_compiled"], /* Rules cannot be compiled: {detail} */
	["Unknown shell shortcut: {name}", "errors.native.unknown_shell_shortcut"], /* Unknown shell shortcut: {name} */
	["connect failed: {detail}", "errors.native.connect_failed"], /* connect failed: {detail} */
	["query error: {detail}", "errors.native.query_error"], /* query error: {detail} */
	["fetch error: {detail}", "errors.native.fetch_error"], /* fetch error: {detail} */
	["Folder renamed from '{source}' to '{target}'", "errors.native.folder_renamed_from_to"], /* Folder renamed from '{source}' to '{target}' */
	['WinGet returned {code}. The application may need attention in its installer.', 'system.native.winget_installer_error'], // WinGet returned {code}. The application may need attention in its installer.
	['Windows could not open this packaged startup setting for editing: {detail}', 'system.native.startup_setting_open_failed'], // Windows could not open this packaged startup setting for editing: {detail}
	['Windows could not update the all-users sign-in setting: {detail}', 'system.native.startup_all_users_update_failed'], // Windows could not update the all-users sign-in setting: {detail}
	['Could not read the {scope} {architecture} application registry.', 'system.native.registry_inventory_unreadable'], // Could not read the {scope} {architecture} application registry.
	['Startup setting changed. Could not save history: {detail}', 'system.native.startup_history_save_failed'], // Startup setting changed. Could not save history: {detail}
	['Could not initialize the Windows startup reader: {detail}', 'system.native.startup_reader_init_failed'], // Could not initialize the Windows startup reader: {detail}
	['Could not connect to the Windows startup reader: {detail}', 'system.native.startup_reader_connect_failed'], // Could not connect to the Windows startup reader: {detail}
	['Could not authorize the Windows startup helper: {detail}', 'system.native.startup_helper_authorize_failed'], // Could not authorize the Windows startup helper: {detail}
	['Could not read Windows packaged startup tasks: {detail}', 'system.native.startup_tasks_read_failed'], // Could not read Windows packaged startup tasks: {detail}
	['Could not read sign-in settings for {source}: {detail}', 'system.native.startup_sign_in_read_failed'], // Could not read sign-in settings for {source}: {detail}
	['Windows could not update the sign-in setting: {detail}', 'system.native.startup_sign_in_update_failed'], // Windows could not update the sign-in setting: {detail}
	['Could not open the startup report connection: {detail}', 'system.native.startup_connection_open_failed'], // Could not open the startup report connection: {detail}
	['Could not receive the Windows startup report: {detail}', 'system.native.startup_report_receive_failed'], // Could not receive the Windows startup report: {detail}
	['Could not save the packaged startup setting: {detail}', 'system.native.startup_setting_save_failed'], // Could not save the packaged startup setting: {detail}
	['Could not decode the Windows startup report: {detail}', 'system.native.startup_report_decode_failed'], // Could not decode the Windows startup report: {detail}
	['Could not inspect the Startup folder entry: {detail}', 'system.native.startup_folder_inspect_failed'], // Could not inspect the Startup folder entry: {detail}
	['Could not read the packaged startup state: {detail}', 'system.native.startup_state_read_failed'], // Could not read the packaged startup state: {detail}
	['Could not find the startup history folder: {detail}', 'system.native.startup_history_directory'], // Could not find the startup history folder: {detail}
	['Could not open the Windows startup reader: {detail}', 'system.native.startup_reader_open_failed'], // Could not open the Windows startup reader: {detail}
	['Could not read startup tasks for {name}: {detail}', 'system.native.startup_task_read_failed'], // Could not read startup tasks for {name}: {detail}
	['Could not identify the FilesUp account: {detail}', 'system.native.startup_account_unknown'], // Could not identify the FilesUp account: {detail}
	['Could not read Windows startup reports: {detail}', 'system.native.startup_reports_read_failed'], // Could not read Windows startup reports: {detail}
	['Could not enumerate the Windows drive: {detail}', 'system.native.disk_enumerate_failed'], // Could not enumerate the Windows drive: {detail}
	['Could not check the installed package: {detail}', 'system.native.startup_package_check_failed'], // Could not check the installed package: {detail}
	['WinGet could not check the catalog ({code}).', 'system.native.winget_catalog_error'], // WinGet could not check the catalog ({code}).
	['Could not open the Windows drive: {detail}', 'system.native.disk_open_failed'], // Could not open the Windows drive: {detail}
	['Could not open the startup entry: {detail}', 'system.native.startup_entry_open_failed'], // Could not open the startup entry: {detail}
	['Could not read the startup entry: {detail}', 'system.native.startup_entry_read_failed'], // Could not read the startup entry: {detail}
	['Could not add the startup entry: {detail}', 'system.native.startup_entry_add_failed'], // Could not add the startup entry: {detail}
	['Windows could not open the item ({code})', 'system.native.windows_open_error'], // Windows could not open the item ({code})
	['Could not read startup history: {detail}', 'system.native.startup_history_read_failed'], // Could not read startup history: {detail}
	['Could not open startup history: {detail}', 'system.native.startup_history_open_failed'], // Could not open startup history: {detail}
	['Could not save Recent Changes: {detail}', 'system.native.recent_save_failed'], // Could not save Recent Changes: {detail}
	['Could not read {source}: {detail}', 'system.native.startup_source_read_failed'], // Could not read {source}: {detail}
	['{count} items skipped.', 'system.native.cleanup_items_skipped'], // {count} items skipped.
];

const escape = (text: string) => text.replace(/[.*+?^$\x7b\x7d()|[\]\\]/g, '\\$&');
const fieldPatterns: Record<string, string> = { count: '(\\d+)', architecture: '(\\S+)' };
const patterns = templates.map(([template, key]) => {
	const parts = template.split(/\{(\w+)\}/);
	const fields = parts.filter((_, index) => index % 2 === 1);
	const pattern = parts.map((part, index) => index % 2 === 0 ? escape(part) : fieldPatterns[part] ?? '(.+?)').join('');
	return { key, fields, pattern: new RegExp('^' + pattern + '$', 's') };
});

export function nativeSystemMessage(translate: Translate, input: unknown, fallback = ''): string {
	const text = input instanceof Error ? input.message : typeof input === 'string' ? input : '';
	if (!text) return fallback;
	const key = messages.get(text);
	if (key) return translate(key, { values: {} });
	for (const entry of patterns) {
		const match = entry.pattern.exec(text);
		if (match) {
			const values = Object.fromEntries(entry.fields.map((field, index) => [field, match[index + 1]]));
			return translate(entry.key, { values });
		}
	}
	return text;
}

/** Format native text at the user interface, preserving details supplied by the OS. */
export function appNativeMessage(input: unknown, fallback = ""): string {
	const text = input instanceof Error ? input.message : typeof input === "string" ? input : "";
	return nativeSystemMessage((key, { values }) => uiMessage(key, text, values), text, fallback);
}
