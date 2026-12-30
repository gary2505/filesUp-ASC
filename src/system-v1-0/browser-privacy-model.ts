export const browserNames = {
	chrome: 'Google Chrome',
	edge: 'Microsoft Edge',
	firefox: 'Firefox'
} as const;

export type CleanupBrowser = keyof typeof browserNames;

export interface BrowserProfiles {
	browser: CleanupBrowser;
	profiles: Array<{ id: string; name: string }>;
}

export const privacyCategories = {
	cache: { labelKey: 'system.cached_images_and_files' /* Cached images and files */, icon: '▧' },
	cookies: { labelKey: 'system.cookies_and_site_data' /* Cookies and site data */, icon: '🍪' },
	history: { labelKey: 'system.browsing_and_download_history' /* Browsing and download history */, icon: '🕒' },
	autofill: { labelKey: 'system.autofill_data' /* Autofill data */, icon: '▤' },
	passwords: { labelKey: 'system.saved_passwords' /* Saved passwords */, icon: '🔒' }
} as const;

export interface BrowserPrivacyScan {
	scanId: string;
	rows: Array<{ id: keyof typeof privacyCategories; bytes: number | null; skipped: number }>;
	sites: string[];
	removableBytes: number;
	removableFiles: number;
}
