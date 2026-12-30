export interface RecoveryShell {
	fatal(cause: unknown): boolean;
	successfulBoot(): void;
	isFatal(): boolean;
	readonly minimalMode: boolean;
	setLocale?(language: string): void;
	getCause(): { category: string } | null;
	getBuildId(): string;
	getSessionId(): string;
	setSnapshot(json: string, options?: { redactComment?: (text: string) => string }): boolean;
	setPolicy(policy: {
		allowExport: boolean;
		allowPersist: boolean;
		allowComments?: boolean;
		/** Show bounded cause detail (message/source/stack) in minimal report; synced from allowDiagnostics. */
		allowDetail?: boolean;
		redactComment?: (text: string) => string;
	}): void;
	setSaveHandler(
		handler: (
			json: string
		) => Promise<{ ok: boolean; path?: string | null; bytes?: number; error?: string | null }>
	): void;
}

export function recoveryShell(): RecoveryShell | undefined {
	return typeof window === 'undefined'
		? undefined
		: (window as unknown as { __filesupRecovery?: RecoveryShell }).__filesupRecovery;
}

/** Admission only: existing writes keep their backend completion/rollback checkpoints. */
export function assertWorkAllowed(): void {
	if (recoveryShell()?.isFatal()) {
		const error = new Error('Recovery is active. Reload before starting new work.');
		error.name = 'AbortError';
		throw error;
	}
}
