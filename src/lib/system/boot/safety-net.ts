/** The synchronous HTML shell owns global recovery listeners; this adapter never installs duplicates. */
let installed = false;

export function installGlobalSafetyNet(): void {
	if (installed || typeof window === 'undefined') return;
	installed = true;
	// If the independent shell cannot run, let the host's startup guard handle that explicit failure.
	if (!(window as Window & { __filesupRecovery?: unknown }).__filesupRecovery) {
		console.warn('[safety-net] Independent recovery shell is unavailable.');
	}
}

export function isSafetyNetInstalled(): boolean {
	return installed;
}
