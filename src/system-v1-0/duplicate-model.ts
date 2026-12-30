export interface DuplicateCopy {
	path: string;
	folder: string;
}

export interface DuplicateGroup {
	name: string;
	bytes: number;
	copies: DuplicateCopy[];
}

export interface DuplicateProgress {
	stage: 'listing' | 'comparing';
	files: number;
	skipped: number;
}

export interface DuplicateScan {
	scanId: string;
	groups: DuplicateGroup[];
	files: number;
	skipped: number;
}

export interface RecycleSelection {
	group: number;
	keep: number;
	remove: number[];
}

export interface RecycleResult {
	moved: number;
	bytes: number;
	skipped: { path: string; reason: string }[];
}
