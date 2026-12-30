export type Source =
	| 'user-run'
	| 'machine-run'
	| 'machine-run32'
	| 'user-folder'
	| 'machine-folder'
	| 'user-package'
	| 'user-autostart'
	| 'machine-autostart'
	| 'user-login'
	| 'user-background'
	| 'machine-background';

export interface EntryKey {
	source: Source;
	name: string;
}

export interface Entry {
	key: EntryKey;
	label: string;
	publisher: string | null;
	description: string | null;
	path: string | null;
	fileStatus: 'available' | 'missing' | 'unresolved';
	location: string;
	command: string | null;
	enabled: boolean | null;
	canChange: boolean;
	requiresAdministrator?: boolean;
	measurement: { cpuUs: number; diskBytes: number } | null;
}

export interface Snapshot {
	entries: Entry[];
	warnings: string[];
	impactRequiresAccess: boolean;
}

export interface Update {
	entry: Entry;
	historyWarning: string | null;
}

export interface HistoryItem {
	label: string;
	change: 'added' | 'enabled' | 'disabled';
	timestamp: string;
}

export const sources: Record<Source, string> = {
	'user-run': 'system.registry_current_user' /* Registry · Current user */,
	'machine-run': 'system.registry_all_users' /* Registry · All users */,
	'machine-run32': 'system.registry_32_bit_all_users' /* Registry (32-bit) · All users */,
	'user-folder': 'system.startup_folder_current_user' /* Startup folder · Current user */,
	'machine-folder': 'system.startup_folder_all_users' /* Startup folder · All users */,
	'user-package': 'system.packaged_startup_task_current_user' /* Packaged startup task · Current user */,
	'user-autostart': 'system.xdg_autostart_current_user' /* XDG Autostart · Current user */,
	'machine-autostart': 'system.xdg_autostart_system' /* XDG Autostart · System */,
	'user-login': 'system.macos_login_items_current_user' /* macOS Login Items · Current user */,
	'user-background': 'system.macos_background_item_current_user' /* macOS background item · Current user */,
	'machine-background': 'system.macos_background_item_system' /* macOS background item · System */
};

export const sourceFilters: readonly {
	value: string;
	labelKey: string;
	match: (source: Source) => boolean;
}[] = [
	{ value: 'all', labelKey: 'system.filter' /* Filter */, match: () => true },
	{ value: 'registry', labelKey: 'system.registry' /* Registry */, match: (source) => source.includes('-run') },
	{ value: 'folder', labelKey: 'system.startup_folder' /* Startup folder */, match: (source) => source.endsWith('-folder') },
	{
		value: 'package',
		labelKey: 'system.packaged_startup_tasks' /* Packaged startup tasks */,
		match: (source) => source === 'user-package'
	},
	{ value: 'autostart', labelKey: 'system.xdg_autostart' /* XDG Autostart */, match: (source) => source.endsWith('-autostart') },
	{ value: 'login', labelKey: 'system.login_items' /* Login Items */, match: (source) => source === 'user-login' },
	{
		value: 'background',
		labelKey: 'system.background_items' /* Background items */,
		match: (source) => source.endsWith('-background')
	},
	{ value: 'user', labelKey: 'system.current_user' /* Current user */, match: (source) => source.startsWith('user-') },
	{
		value: 'machine',
		labelKey: 'system.system_all_users' /* System / all users */,
		match: (source) => source.startsWith('machine-')
	}
];

export const idFor = ({ key }: Entry) => JSON.stringify([key.source, key.name]);
export const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? path;
export const needsReview = ({ fileStatus, enabled }: Entry) =>
	fileStatus !== 'available' || enabled === null;

export function readOnlyReason(entry: Entry): string {
	if (entry.key.source === 'user-package') return 'system.windows_has_not_exposed_an_editable_user_setting_for_this_packaged' /* Windows has not exposed an editable user setting for this packaged startup task. */;
	if (entry.enabled === null) return 'system.windows_did_not_report_a_recognized_sign_in_setting' /* Windows did not report a recognized sign-in setting. */;
	return 'system.windows_permissions_prevent_filesup_from_changing_this_setting' /* Windows permissions prevent FilesUp from changing this setting. */;
}

export const impactLabels = {
	high: 'system.high' /* High */,
	medium: 'system.medium' /* Medium */,
	low: 'system.low' /* Low */,
	missing: 'system.missing_file' /* Missing file */,
	unresolved: 'system.check_file' /* Check file */,
	unknown: 'system.check_setting' /* Check setting */,
	unmeasured: 'system.not_measured' /* Not measured */,
	none: 'system.none' /* None */
};

export function impact(entry: Entry): keyof typeof impactLabels {
	if (entry.fileStatus === 'missing') return 'missing';
	if (entry.enabled === false) return 'none';
	if (entry.measurement) {
		const { cpuUs, diskBytes } = entry.measurement;
		if (cpuUs > 1_000_000 || diskBytes > 3 * 1024 * 1024) return 'high';
		if (cpuUs >= 300_000 || diskBytes >= 292 * 1024) return 'medium';
		return 'low';
	}
	if (entry.fileStatus === 'unresolved') return 'unresolved';
	return entry.enabled === null ? 'unknown' : 'unmeasured';
}

