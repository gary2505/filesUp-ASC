import { derived } from 'svelte/store';
import { tFallback } from '$lib/features/languages/i18n';
import { p1Drives } from '$lib/features/sidepanel/side-panel-store';
import { basenameFromPath, normalizeForCompare } from '$lib/P2/parts/folderTreePanelPathUtils';
import { isDriveRoot } from '$lib/P2/utils/breadcrumbPath';
import type { Tab } from './active-tab-store';
import { DEFAULT_TAB_PATHS, tabPaths } from './tab-paths.store';

export const tabDriveNames = derived(p1Drives, (drives) => new Map(
	drives.map((drive) => [normalizeForCompare(drive.path), drive.name] as const)
));

const systemDrive = DEFAULT_TAB_PATHS.p2Path;
const systemDriveKey = normalizeForCompare(systemDrive);

function explorerTitle(path: string, driveNames: Map<string, string>): string {
	const driveKey = normalizeForCompare(path);
	const label = driveNames.get(driveKey);
	if (label) return label;
	if (driveKey === systemDriveKey) return 'Windows (C:)';
	if (isDriveRoot(path)) return `Local Disk (${path.slice(0, 2).toUpperCase()})`;
	return basenameFromPath(path);
}

export const tabLabel = derived(
	[tabPaths, tabDriveNames, tFallback],
	([paths, driveNames, translate]) => (tab: Tab): string => {
		const title = tab.layoutType === 'explorer'
			? explorerTitle(paths[tab.id]?.p2Path || systemDrive, driveNames)
			: tab.layoutType === 'services'
				? translate('system_tools', 'System Tools')
				: translate(tab.title);
		const prefix = tab.prefix ?? '';
		return prefix ? `${prefix}${prefix.endsWith(':') ? '' : ':'}${title}` : title;
	}
);
