export type OpPolicy = {
	timeoutMs: number;
	retries: number;
	jitter?: boolean;
	// optional: custom retry predicate per op
	shouldRetryName?: string; // references a named predicate in `retryPredicates`
};

export const retryPredicates: Record<string, (e: unknown) => boolean> = {
	timeoutOnly: (e) => e?.constructor?.name === 'TimeoutError',
	timeoutAnd5xx: (e: any) => e?.name === 'TimeoutError' || (e?.isHttp && e.status >= 500)
};

export const defaultPolicy: OpPolicy = {
	timeoutMs: 4000,
	retries: 1,
	jitter: true
};

export const opPolicies: Record<string, Partial<OpPolicy>> = {
    // Office mutations are revisioned and must never be automatically retried.
    'office.open': { timeoutMs: 60000, retries: 0 },
    'office.cancel_open': { timeoutMs: 5000, retries: 0 },
    'office.info': { timeoutMs: 10000, retries: 0 },
    'office.read_blocks': { timeoutMs: 10000, retries: 0 },
    'office.read_nodes': { timeoutMs: 10000, retries: 0 },
    'office.apply': { timeoutMs: 30000, retries: 0 },
    'office.surface': { timeoutMs: 30000, retries: 0 },
    'office.assess_save': { timeoutMs: 60000, retries: 0 },
    'office.cleanup': { timeoutMs: 60000, retries: 0 },
    'office.recheck': { timeoutMs: 60000, retries: 0 },
    'pdf.access': { timeoutMs: 60000, retries: 0 },
    'office.save': { timeoutMs: 60000, retries: 0 },
    'office.stage_export': { timeoutMs: 1800000, retries: 0 },
    'office.finish_export': { timeoutMs: 60000, retries: 0 },
    'office.layout': { timeoutMs: 60000, retries: 0 },
    'office.render_page': { timeoutMs: 30000, retries: 0 },
    'office.close': { timeoutMs: 10000, retries: 0 },
	// per-operation overrides (name them freely and reuse everywhere)
	'fs.loadFolderContents': { timeoutMs: 4000, retries: 2, shouldRetryName: 'timeoutOnly' },
	'fs.delete': { timeoutMs: 6000, retries: 0 },
	// Wait for the backend's final summary, even for very large trees.
	'fs.deleteBatch': { timeoutMs: 0, retries: 0 },
	'net.search': { timeoutMs: 7000, retries: 1, shouldRetryName: 'timeoutAnd5xx' },
	'components.import': { timeoutMs: 3000, retries: 1, shouldRetryName: 'timeoutOnly' },

	// ✅ NEW: MyPC Panel pinned folders operations
	'mypc.loadPinnedFolders': { timeoutMs: 10000, retries: 1, shouldRetryName: 'timeoutOnly' },
	'mypc.validatePinnedPath': { timeoutMs: 8000, retries: 1, shouldRetryName: 'timeoutOnly' },
	'mypc.savePinnedList': { timeoutMs: 8000, retries: 1, shouldRetryName: 'timeoutOnly' },
	'mypc.loadDrives': { timeoutMs: 5000, retries: 2, shouldRetryName: 'timeoutOnly' },

	// ✅ Production upgrade policies (GPS integration)
	'fs.loadFolder': { timeoutMs: 30000, retries: 2, shouldRetryName: 'timeoutOnly' },
	'fs.listDir': { timeoutMs: 30000, retries: 2, shouldRetryName: 'timeoutOnly' },
	// 🔍 Global Search (global-search-v1): walks whole trees — long, never retried.
	'search.names': { timeoutMs: 60000, retries: 0 },
	'search.text': { timeoutMs: 60000, retries: 0 },
	'search.largest': { timeoutMs: 60000, retries: 0 },
	'search.recent': { timeoutMs: 60000, retries: 0 },
	// 🔍 Global Search: does the root own a subfolder (stops at the first one).
	'search.hasSubfolders': { timeoutMs: 10000, retries: 0 },
	'search.probeExclusions': { timeoutMs: 10000, retries: 0 },
	// 🔍 Global Search ignore rules: small root files, never retried (a write must not repeat).
	'search.ignoreRead': { timeoutMs: 10000, retries: 0 },
	'search.ignoreWrite': { timeoutMs: 10000, retries: 0 },
	'search.ignoreExplain': { timeoutMs: 10000, retries: 0 },
	// 🔍 File compare (compare-v1): the diff of two files — never retried, the store cancels a
	// replaced run itself.
	'compare.text': { timeoutMs: 30000, retries: 0 },
	'compare.stamp': { timeoutMs: 5000, retries: 0 },
	'compare.save': { timeoutMs: 30000, retries: 0 },
	'compare.start': { timeoutMs: 30000, retries: 0 },
	'compare.cancel': { timeoutMs: 5000, retries: 0 },
	'file.pick': { timeoutMs: 600000, retries: 0 },
	'documents.create': { timeoutMs: 30000, retries: 0 },
	'documents.draft': { timeoutMs: 30000, retries: 0 },
	'documents.readBytes': { timeoutMs: 30000, retries: 0 },
	'documents.readRtf': { timeoutMs: 30000, retries: 0 },
	'documents.openExternal': { timeoutMs: 10000, retries: 0 },
	'converter.capabilities': { timeoutMs: 30000, retries: 1, shouldRetryName: 'timeoutOnly' },
	'converter.inputs': { timeoutMs: 30000, retries: 0 },
	'converter.pdfPageSelection': { timeoutMs: 30000, retries: 0 },
	'converter.pick': { timeoutMs: 600000, retries: 0 },
	'converter.ocrPlan': { timeoutMs: 180000, retries: 0 },
	'converter.ocrPage': { timeoutMs: 180000, retries: 0 },
	'converter.renderReply': { timeoutMs: 30000, retries: 0 },
	'converter.run': { timeoutMs: 1800000, retries: 0 },
	'converter.result': { timeoutMs: 10000, retries: 0 },
	'p0.openGitHub': { timeoutMs: 5000, retries: 0 },
	'p0.openSystemTool': { timeoutMs: 10000, retries: 0 },
	'p0.listCleanupBrowsers': { timeoutMs: 5000, retries: 0 },
	'p0.listBrowserProfiles': { timeoutMs: 10000, retries: 0 },
	'p0.scanBrowserPrivacy': { timeoutMs: 120000, retries: 0 },
	'p0.clearBrowserCache': { timeoutMs: 120000, retries: 0 },
	'p0.scanDiskCleanup': { timeoutMs: 180000, retries: 0 },
	'p0.scanDiskUsage': { timeoutMs: 600000, retries: 0 },
	'p0.systemDiskCapacity': { timeoutMs: 10000, retries: 0 },
	'p0.scanInstalledAppSummary': { timeoutMs: 160000, retries: 0 },
	'p0.quickScanHistory': { timeoutMs: 10000, retries: 0 },
	'p0.readRecentChanges': { timeoutMs: 10000, retries: 0 },
	'p0.refreshRecentChanges': { timeoutMs: 120000, retries: 0 },
	'p0.duplicateScanFolders': { timeoutMs: 10000, retries: 0 },
	'p0.scanDuplicateFiles': { timeoutMs: 600000, retries: 0 },
	'p0.recycleDuplicateCopies': { timeoutMs: 600000, retries: 0 },
	'p0.scanInstalledApps': { timeoutMs: 60000, retries: 0 },
	'p0.checkInstalledAppUpdates': { timeoutMs: 120000, retries: 0 },
	'p0.changeInstalledApp': { timeoutMs: 900000, retries: 0 },
	'p0.systemAppIcon': { timeoutMs: 5000, retries: 0 },
	'p0.cleanDiskCategories': { timeoutMs: 180000, retries: 0 },
	'startup.list': { timeoutMs: 20000, retries: 0 },
	'startup.impact': { timeoutMs: 180000, retries: 0 },
	'startup.change': { timeoutMs: 15000, retries: 0 },
	'startup.machineChange': { timeoutMs: 210000, retries: 0 },
	'startup.history': { timeoutMs: 5000, retries: 0 },
	'startup.file': { timeoutMs: 5000, retries: 0 },
	// Dev servers can keep streaming until the user stops them.
	'terminal.run': { timeoutMs: 2_147_483_647, retries: 0 },
	'terminal.stop': { timeoutMs: 5000, retries: 0 },
	'thumb.batch': { timeoutMs: 20000, retries: 1 },
	'thumb.single': { timeoutMs: 10000, retries: 1 },
	'ops.copy': { timeoutMs: 120000, retries: 0 }, // 2 min, no retry
	'ops.move': { timeoutMs: 120000, retries: 0 },
	'ops.delete': { timeoutMs: 60000, retries: 0 }, // 1 min, no retry
	'ops.rename': { timeoutMs: 10000, retries: 0 },
	'watcher.start': { timeoutMs: 5000, retries: 1 },
	'watcher.stop': { timeoutMs: 2000, retries: 0 },

	// ✅ i18n locale loading
	'i18n.loadLocale': { timeoutMs: 5000, retries: 2, shouldRetryName: 'timeoutOnly' },
	'i18n.loadFallback': { timeoutMs: 5000, retries: 1, shouldRetryName: 'timeoutOnly' },

	// ✅ Settings and session operations
	'uiScale.read': { timeoutMs: 5000, retries: 0 },
	'uiScale.change': { timeoutMs: 5000, retries: 0 },
	'settings.read': { timeoutMs: 3000, retries: 2, shouldRetryName: 'timeoutOnly' },
	'settings.write': { timeoutMs: 5000, retries: 1, shouldRetryName: 'timeoutOnly' },
	'session.load': { timeoutMs: 3000, retries: 2, shouldRetryName: 'timeoutOnly' },
	'session.save': { timeoutMs: 5000, retries: 1, shouldRetryName: 'timeoutOnly' }
};
