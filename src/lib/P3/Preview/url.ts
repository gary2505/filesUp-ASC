// src/lib/P3/url.ts
// @ts-ignore - convertFileSrc exists in @tauri-apps/api/core 2.x
import { convertFileSrc } from '@tauri-apps/api/core';
import { createDebugLogger } from '$lib/system/logging/unified-logger';

// Create logger for this component
const log = createDebugLogger('fileUrl');
const SCOPE = 'ui' as const;

export function fileUrl(path: string): string {
	try {
		// Use Tauri's asset protocol to load local files in webview
		const result = convertFileSrc(path);
		log.debug(SCOPE, 'convert', 'Converting path to URL', {
			input: path,
			output: result
		});
		return result;
	} catch (error) {
		log.error(SCOPE, 'convert', 'Failed to convert file path to URL', { error });
		// Fallback - try asset protocol directly
		const normalized = path.replace(/\\/g, '/');
		return `asset://localhost/${encodeURIComponent(normalized)}`;
	}
}

// 🔍 SEARCH: "slashed asset url" - convertFileSrc encodes the whole path as ONE URL segment
// (backslashes → %5C), so relative refs inside a previewed HTML document resolve one level
// too high. Rewriting %5C to real slashes turns it into a proper URL path hierarchy.
export function fileUrlSlashed(path: string): string {
	return fileUrl(path).replace(/%5C/gi, '/').replace(/%2F/gi, '/');
}
