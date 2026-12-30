export interface InstalledApp {
	id: string;
	name: string;
	publisher: string | null;
	version: string | null;
	description: string | null;
	estimatedBytes: number | null;
	location: string | null;
	iconPath: string | null;
	website: string | null;
	kind: 'desktop' | 'packaged';
}

export interface InstalledAppUpdate {
	appId: string;
	availableVersion: string | null;
	canUninstall: boolean;
}

export interface AppUpdateRecord {
	name: string;
	from: string;
	to: string;
	at: number;
}

export interface InstalledAppsScan {
	scanId: string;
	apps: InstalledApp[];
	warnings: string[];
	canCheckUpdates: boolean;
	history: AppUpdateRecord[];
}

export type InstalledAppChange = 'update' | 'uninstall';
