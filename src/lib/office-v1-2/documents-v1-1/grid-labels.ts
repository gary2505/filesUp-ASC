const characters = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const gridLabelLimit = 30;
const ellipsis = '...';
const pathSeparator = /[/\\]/u;

function labelCharacters(value: string): string[] {
	return Array.from(characters.segment(value), ({ segment }) => segment);
}

function trimLabel(name: string, labelLimit: number): string {
	const segments = labelCharacters(name);
	if (segments.length <= labelLimit) return name;
	const prefix = segments.slice(0, labelLimit).join('');
	const wholeWords = /^\s/u.test(segments[labelLimit]) ? prefix : prefix.replace(/\s+\S*$/u, '');
	return `${wholeWords.trimEnd() || prefix}${ellipsis}`;
}

export function folderLabel(name: string): string {
	return trimLabel(name, 15);
}

export function fileLabel(name: string): { stem: string; extension: string } {
	const dot = name.lastIndexOf('.');
	if (dot <= 0 || dot === name.length - 1) return { stem: trimLabel(name, gridLabelLimit), extension: '' };
	const extension = name.slice(dot);
	const stemLimit = Math.max(0, gridLabelLimit - labelCharacters(extension).length);
	return { stem: trimLabel(name.slice(0, dot), stemLimit), extension };
}

export function locationLabel(path: string, limit = gridLabelLimit): string {
	const segments = labelCharacters(path);
	if (segments.length <= limit) return path;
	const cutoff = segments.length - limit + ellipsis.length;
	const suffix = segments.slice(cutoff).join('');
	const separator = suffix.slice(0, -1).search(pathSeparator);
	const startsInsideFolder = !pathSeparator.test(segments[cutoff - 1]);
	return ellipsis + (startsInsideFolder && separator >= 0 ? suffix.slice(separator) : suffix);
}
