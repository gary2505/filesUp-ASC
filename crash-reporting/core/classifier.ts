export type ErrorCategory = 'cancelled' | 'startup' | 'resource' | 'fatal' | 'runtime';
export interface ErrorContext {
	startup?: boolean;
	criticalResource?: boolean;
	fatal?: boolean;
}
export interface ClassifiedError {
	category: ErrorCategory;
	fatal: boolean;
	expected: boolean;
}

/** Inspect own data properties only: classifying an unknown error must not run getters. */
export function ownData(value: unknown, key: string): unknown {
	if ((typeof value !== 'object' && typeof value !== 'function') || value === null)
		return undefined;
	try {
		const descriptor = Object.getOwnPropertyDescriptor(value, key);
		return descriptor && 'value' in descriptor ? descriptor.value : undefined;
	} catch {
		return undefined;
	}
}

/** Error.stack is an own accessor on some engines; the crash report needs its text. */
export function stackText(value: unknown): unknown {
	try {
		return (value as { stack?: unknown } | null | undefined)?.stack;
	} catch {
		return undefined;
	}
}

/** Hosts mark fatal contexts explicitly; ordinary timeout text is never a fatal signal. */
export function classifyError(value: unknown, context: ErrorContext = {}): ClassifiedError {
	const name = ownData(value, 'name');
	const code = ownData(value, 'code');
	const cancelled =
		name === 'AbortError' ||
		code === 'ABORT_ERR' ||
		code === 'ERR_CANCELLED' ||
		ownData(value, 'cancelled') === true;
	if (context.startup) return { category: 'startup', fatal: true, expected: false };
	if (context.criticalResource) return { category: 'resource', fatal: true, expected: false };
	if (context.fatal) return { category: 'fatal', fatal: true, expected: false };
	if (cancelled) return { category: 'cancelled', fatal: false, expected: true };
	return { category: 'runtime', fatal: false, expected: false };
}
