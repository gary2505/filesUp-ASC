import defaults from './font-defaults.json';

export const fontDefaults = defaults;
export const defaultFontPx = defaults.sizePt * 96 / 72;

export function fontFamily(format: 'text' | 'preview' | 'pdf', preferred?: string): string {
	const families = preferred ? [preferred, ...defaults[format]] : defaults[format];
	return [...new Set(families)].join(', ');
}
