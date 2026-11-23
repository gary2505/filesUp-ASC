import type { EditCommand, NodeId } from './office-types';

/** Compute one replacement using Unicode scalar boundaries and native UTF-8 offsets. */
export function paragraphChange(id: NodeId, before: string, after: string): EditCommand | null {
	if (before === after) return null;
	const previous = Array.from(before);
	const next = Array.from(after);
	let prefix = 0;
	let suffix = 0;
	while (prefix < previous.length && prefix < next.length && previous[prefix] === next[prefix])
		prefix++;
	while (
		suffix < previous.length - prefix &&
		suffix < next.length - prefix &&
		previous[previous.length - 1 - suffix] === next[next.length - 1 - suffix]
	)
		suffix++;
	const encoder = new TextEncoder();
	return {
		type: 'replace-range',
		range: {
			start: {
				paragraph: id,
				utf8Offset: encoder.encode(previous.slice(0, prefix).join('')).length
			},
			end: {
				paragraph: id,
				utf8Offset: encoder.encode(previous.slice(0, previous.length - suffix).join('')).length
			}
		},
		text: next.slice(prefix, next.length - suffix).join('')
	};
}
