/**
 * Simple LRU cache for children lists and computed columns
 * Reduces redundant FS reads and sort calculations
 */

/**
 * @param ttlMs - optional entry age limit; expired entries act as misses (0 = no TTL).
 * FS-data caches MUST set a TTL: the fs watcher only covers folders open in a panel,
 * so external changes elsewhere would otherwise stay invisible until eviction.
 */
export function makeLRU<K, V>(max = 128, ttlMs = 0) {
	const m = new Map<K, { v: V; at: number }>();
	const isFresh = (e: { v: V; at: number }) => ttlMs <= 0 || Date.now() - e.at <= ttlMs;
	return {
		get: (k: K): V | undefined => {
			const e = m.get(k);
			if (!e) return undefined;
			if (!isFresh(e)) {
				m.delete(k);
				return undefined;
			}
			return e.v;
		},
		set: (k: K, v: V) => {
			if (m.has(k)) m.delete(k);
			m.set(k, { v, at: Date.now() });
			if (m.size > max) {
				const firstKey = m.keys().next().value;
				if (firstKey !== undefined) m.delete(firstKey);
			}
		},
		has: (k: K) => {
			const e = m.get(k);
			return !!e && isFresh(e);
		},
		delete: (k: K) => m.delete(k),
		keys: () => m.keys(),
		clear: () => m.clear(),
		get size() {
			return m.size;
		}
	};
}

export const lru = {
	// 30s TTL mirrors DirectoryCache/`performanceSettings.cache.ttlSeconds` defaults,
	// so revisiting a folder re-reads disk after external changes
	children: makeLRU<string, any[]>(128, 30_000), // path -> children
	keyCols: makeLRU<string, number[]>(128) // (path|sort) -> column key cache (pure compute, no TTL)
};

// Alias for backward compatibility with old FolderTreePanel
export const createLRU = makeLRU;
