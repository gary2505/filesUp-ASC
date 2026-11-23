import { describe, expect, it } from 'vitest';
import { paragraphChange } from './office-text';
describe('Office text commands', () => {
	it('uses UTF-8 positions around accented and surrogate-pair characters', () => {
		expect(paragraphChange('p', 'café 👩‍💻!', 'café 👩‍💻?')).toEqual({
			type: 'replace-range',
			range: { start: { paragraph: 'p', utf8Offset: 17 }, end: { paragraph: 'p', utf8Offset: 18 } },
			text: '?'
		});
	});
	it('does not split surrogate pairs when replacing emoji', () => {
		expect(paragraphChange('p', 'a😀z', 'a😃z')).toEqual({
			type: 'replace-range',
			range: { start: { paragraph: 'p', utf8Offset: 1 }, end: { paragraph: 'p', utf8Offset: 5 } },
			text: '😃'
		});
	});
	it('emits no command for an unchanged buffer', () => {
		expect(paragraphChange('p', 'same', 'same')).toBeNull();
	});
});
