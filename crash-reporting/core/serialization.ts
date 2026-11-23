import { ownData } from './classifier';

export type JsonValue =
	| null
	| boolean
	| number
	| string
	| JsonValue[]
	| { [key: string]: JsonValue };
export interface SerializationLimits {
	maxBytes: number;
	maxDepth: number;
	maxNodes: number;
	maxStringLength: number;
	maxEntries: number;
}
export const DEFAULT_LIMITS: Readonly<SerializationLimits> = Object.freeze({
	maxBytes: 64 * 1024,
	maxDepth: 7,
	maxNodes: 1200,
	maxStringLength: 1024,
	maxEntries: 60
});

export function serializationLimits(
	limits: Partial<SerializationLimits> = {}
): SerializationLimits {
	const cap = (value: number | undefined, fallback: number, min: number, max: number) =>
		typeof value === 'number' && Number.isFinite(value)
			? Math.max(min, Math.min(max, Math.floor(value)))
			: fallback;
	return {
		maxBytes: cap(limits.maxBytes, DEFAULT_LIMITS.maxBytes, 256, 256 * 1024),
		maxDepth: cap(limits.maxDepth, DEFAULT_LIMITS.maxDepth, 1, 12),
		maxNodes: cap(limits.maxNodes, DEFAULT_LIMITS.maxNodes, 8, 4000),
		maxStringLength: cap(limits.maxStringLength, DEFAULT_LIMITS.maxStringLength, 16, 4096),
		maxEntries: cap(limits.maxEntries, DEFAULT_LIMITS.maxEntries, 1, 100)
	};
}

export function utf8Bytes(text: string): number {
	return new TextEncoder().encode(text).byteLength;
}

/** Bound before regex work. Strings are sensitive even when a field name is innocuous. */
export function redactText(value: string, maxLength = 1024): string {
	const bounded = value.slice(0, Math.max(0, Math.min(maxLength, 4096)));
	return bounded
		.replace(/(?:https?|ftp|file|mailto):[^\s<>"']+/gi, '[URL]')
		.replace(/\b[A-Z]:[\\/][^\s<>"']*/gi, '[PATH]')
		.replace(/\\\\[^\s<>"']+/g, '[PATH]')
		.replace(/(?:^|[\s(=])\/(?:[^\s<>"')]+\/?)+/g, ' [PATH]')
		.replace(/\b[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}\b/g, '[EMAIL]')
		.replace(/\b(?:bearer\s+)[\w.+/=-]+/gi, '[SECRET]')
		.replace(
			/\b(?:password|passwd|secret|token|api[_-]?key|authorization|cookie)\s*[=:]\s*(?:"[^"]*"|'[^']*'|[^\s,;]+)/gi,
			'[SECRET]'
		)
		.replace(/\b(?:sk-|ghp_|github_pat_|AKIA)[\w-]{8,}/g, '[SECRET]')
		.replace(/\b[A-Za-z0-9+/_-]{32,}={0,2}\b/g, '[TOKEN]')
		.concat(value.length > bounded.length ? ' [TRUNCATED]' : '');
}

// Unknown fields are dropped rather than attempting to enumerate private host structures.
const FIELDS = new Set([
	'ts',
	'timestamp',
	'createdAt',
	'updatedAt',
	'duration',
	'durationMs',
	'elapsedMs',
	'level',
	'scope',
	'type',
	'kind',
	'category',
	'name',
	'code',
	'panel',
	'phase',
	'status',
	'id',
	'opId',
	'progress',
	'folders',
	'files',
	'sizeBytes',
	'bytes',
	'count',
	'total',
	'flag',
	'ok',
	'success',
	'cancelled',
	'error',
	'message',
	'data',
	'details',
	'reason',
	'content',
	'interruptedSession',
	'truncated',
	'omitted'
]);
const FREE_TEXT = new Set(['message', 'error', 'reason', 'content', 'details', 'data']);

interface WalkOptions {
	allowlist: boolean;
	omitFreeText: boolean;
}

/** No getters, toJSON calls, prototype traversal or unbounded key allocation. */
function normalize(input: unknown, limits: SerializationLimits, options: WalkOptions): JsonValue {
	const seen = new WeakSet<object>();
	let nodes = 0;
	let work = 0;
	let stringBudget = Math.max(64, Math.floor(limits.maxBytes / 3));
	const walk = (value: unknown, depth: number, key = ''): JsonValue => {
		if (++nodes > limits.maxNodes || ++work > limits.maxNodes * 4)
			return '[OMITTED: traversal limit]';
		if (typeof value === 'string') {
			if (options.omitFreeText && FREE_TEXT.has(key)) return '[OMITTED: free text]';
			if (stringBudget < 1) return '[OMITTED: byte budget]';
			const text = redactText(value, Math.min(limits.maxStringLength, stringBudget));
			stringBudget -= text.length;
			return text;
		}
		if (value === null || typeof value === 'boolean') return value;
		if (typeof value === 'number') return Number.isFinite(value) ? value : '[OMITTED: non-finite]';
		if (typeof value === 'bigint') return '[OMITTED: BigInt]';
		if (typeof value !== 'object') return '[OMITTED: unsupported]';
		if (depth >= limits.maxDepth) return '[OMITTED: depth limit]';
		if (seen.has(value)) return '[OMITTED: cycle]';
		seen.add(value);
		let isArray = false;
		try {
			isArray = Array.isArray(value);
		} catch {
			return '[OMITTED: inaccessible]';
		}
		if (isArray) {
			const result: JsonValue[] = [];
			const length = ownData(value, 'length');
			const count = typeof length === 'number' ? Math.min(length, limits.maxEntries) : 0;
			for (
				let index = 0;
				index < count && nodes < limits.maxNodes && work < limits.maxNodes * 4;
				index++
			) {
				try {
					const descriptor = Object.getOwnPropertyDescriptor(value, String(index));
					result.push(
						descriptor && 'value' in descriptor
							? walk(descriptor.value, depth + 1)
							: '[OMITTED: accessor]'
					);
				} catch {
					result.push('[OMITTED: inaccessible]');
				}
			}
			if (typeof length === 'number' && length > result.length)
				result.push('[OMITTED: entry limit]');
			return result;
		}
		const result: { [key: string]: JsonValue } = Object.create(null);
		// Enumerating with a bounded iterator avoids Object.keys allocation on huge ordinary objects.
		try {
			let count = 0;
			for (const property in value) {
				if (
					++work > limits.maxNodes * 4 ||
					count >= limits.maxEntries ||
					nodes >= limits.maxNodes
				) {
					result.omitted = '[OMITTED: traversal limit]';
					break;
				}
				if (property === '__proto__' || property === 'constructor' || property === 'prototype')
					continue;
				if (options.allowlist && !FIELDS.has(property)) continue;
				const descriptor = Object.getOwnPropertyDescriptor(value, property);
				if (!descriptor) continue;
				count++;
				const safeKey = redactText(property, 60);
				result[safeKey] =
					'value' in descriptor
						? walk(descriptor.value, depth + 1, property)
						: '[OMITTED: accessor]';
			}
			// Error.message/name are commonly non-enumerable; never include raw stack text.
			const message = ownData(value, 'message');
			if (typeof message === 'string' && !('message' in result))
				result.message = walk(message, depth + 1, 'message');
			const name = ownData(value, 'name');
			if (typeof name === 'string' && !('name' in result))
				result.name = walk(name, depth + 1, 'name');
		} catch {
			result.omitted = '[OMITTED: inaccessible]';
		}
		return result;
	};
	return walk(input, 0);
}

export function sanitizeEvidence(
	input: unknown,
	requested: Partial<SerializationLimits> = {}
): JsonValue {
	return normalize(input, serializationLimits(requested), { allowlist: true, omitFreeText: true });
}

/**
 * Bounded crash stack: keeps `at <fn>` and the trailing :line:col, replaces the
 * URL/path segment, and strips `@` so frames survive report validation.
 */
export function redactStackFrames(stack: unknown, maxFrames = 12): string | undefined {
	if (typeof stack !== 'string' || !stack.trim()) return undefined;
	const frames: string[] = [];
	for (const line of stack.split('\n')) {
		if (!line.trim()) continue;
		const position = /(\d+):(\d+)\s*\)?\s*$/.exec(line);
		let cleaned = redactText(line, 256)
			.replace(/@/g, '+')
			.replace(/\s+/g, ' ')
			.trim();
		// URL/PATH patterns swallow a trailing ')' along with the location; repair it.
		const opens = (cleaned.match(/\(/g) ?? []).length;
		const closes = (cleaned.match(/\)/g) ?? []).length;
		if (opens > closes) cleaned = `${cleaned}${')'.repeat(opens - closes)}`;
		frames.push(position ? `${cleaned} ${position[1]}:${position[2]}` : cleaned);
		if (frames.length >= maxFrames) break;
	}
	return frames.length ? frames.join('\n') : undefined;
}

/** Valid JSON even when input has cycles, getters, BigInt, oversized Unicode or toJSON. */
export function boundedSerialize(
	input: unknown,
	requested: Partial<SerializationLimits> = {}
): string {
	const limits = serializationLimits(requested);
	const safe = normalize(input, limits, { allowlist: false, omitFreeText: false });
	let json = JSON.stringify(safe);
	if (utf8Bytes(json) <= limits.maxBytes) return json;
	// The normalized allocation was already bounded; retain a small explicit valid-JSON marker.
	json = JSON.stringify({ omitted: 'Report exceeds UTF-8 byte limit', truncated: true });
	return json;
}
