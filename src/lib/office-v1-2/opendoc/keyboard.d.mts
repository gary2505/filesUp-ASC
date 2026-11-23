import type { NavigationDirection } from '../office-types';
export function navigationDirection(event: KeyboardEvent, platform?: string): NavigationDirection | null;
export function keyboardPlatform(source?: unknown): 'apple' | 'standard';
