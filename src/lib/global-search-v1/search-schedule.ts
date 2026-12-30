// src/lib/global-search-v1/search-schedule.ts
// Pure scheduling for the folder (disk) search, unit-tested in search-schedule.test.ts.
// global-search.svelte owns the Svelte state; this module owns timing only — the
// debounce, the per-branch minimum length and the request sequence that keeps late
// results from overwriting newer ones. Quick mode (recent/largest) does not use it:
// those walks do not depend on the query.

/** Starting default: a search starts this long after the LAST change of the query. */
export const SEARCH_DEBOUNCE_MS = 500;
/** Starting defaults for the automatic search; Enter runs a shorter query at once. */
export const TEXT_MIN_CHARS = 3;
export const NAMES_MIN_CHARS = 2;

/** What the user selected and typed. Length rules apply to the trimmed query. */
export interface SearchInput {
	query: string;
	/** Text search (file contents) selected. */
	text: boolean;
	/** File and/or Folder search (names) selected. */
	names: boolean;
}

/** Branches one request runs. Text and File/Folder are separate Rust walks. */
export interface SearchBranches {
	text: boolean;
	names: boolean;
}

/** Part of the selection is waiting for Enter; `min` is the length it still needs. */
export type SearchHint = { kind: 'tooShort' | 'textNeedsMore'; min: number };

export type SearchPlan =
	| { kind: 'empty' }
	| { kind: 'tooShort'; min: number }
	| { kind: 'namesOnly'; min: number; branches: SearchBranches }
	| { kind: 'run'; branches: SearchBranches };

type RunnablePlan = Extract<SearchPlan, { kind: 'run' | 'namesOnly' }>;

/**
 * Decides what an input searches. `force` (Enter) runs every selected branch on the
 * current non-empty query, bypassing both minimum lengths.
 */
export function planSearch(input: SearchInput, force: boolean): SearchPlan {
	const len = input.query.trim().length;
	if (len === 0 || (!input.text && !input.names)) return { kind: 'empty' };
	const text = input.text && (force || len >= TEXT_MIN_CHARS);
	const names = input.names && (force || len >= NAMES_MIN_CHARS);
	if (text || names) {
		// Text selected but still too short while names qualify: say how to start it.
		return input.text && !text
			? { kind: 'namesOnly', min: TEXT_MIN_CHARS, branches: { text, names } }
			: { kind: 'run', branches: { text, names } };
	}
	// Nothing qualifies yet: report the nearest minimum among the selected branches.
	return { kind: 'tooShort', min: input.names ? NAMES_MIN_CHARS : TEXT_MIN_CHARS };
}

/** Identity of a request: which branches run for which query. */
function requestKey(input: SearchInput, branches: SearchBranches): string {
	return `${branches.text ? 1 : 0}${branches.names ? 1 : 0}:${input.query.trim()}`;
}

export interface SearchSchedulerHooks {
	/**
	 * Starts one request per branch in `branches` and returns what stops each of them
	 * (the Rust walk). `seq` identifies the request for `isStale` / `finish`; `hint` is
	 * the part of the selection that is waiting for Enter.
	 */
	start(seq: number, branches: SearchBranches, hint: SearchHint | null): (() => void)[];
	/**
	 * Nothing runs for this input: `null` = no query (clear the results), otherwise why
	 * the query waits and how to start it anyway.
	 */
	hold(hint: SearchHint | null): void;
}

/**
 * One query search lifecycle. Every change stops the running request at once — all of
 * its branches, in Rust too — before the replacement is debounced, and the sequence
 * number makes everything the old request still reports stale.
 */
export class SearchScheduler {
	private seq = 0;
	private timer: ReturnType<typeof setTimeout> | undefined;
	private stops: (() => void)[] = [];
	/** Identity of the running request; null once it finished. */
	private running: string | null = null;

	constructor(private readonly hooks: SearchSchedulerHooks) {}

	/** True for a request that was replaced or stopped: ignore its late results and errors. */
	isStale(seq: number): boolean {
		return seq !== this.seq;
	}

	/** The query, scope or an option changed: stop everything, then debounce a replacement. */
	schedule(input: SearchInput): void {
		this.stop();
		const plan = planSearch(input, false);
		if (plan.kind === 'empty') {
			this.hooks.hold(null);
		} else if (plan.kind === 'tooShort') {
			this.hooks.hold({ kind: 'tooShort', min: plan.min });
		} else {
			this.timer = setTimeout(() => this.launch(input, plan), SEARCH_DEBOUNCE_MS);
		}
	}

	/** Enter: drop the pending debounce and run the current non-empty query at once. */
	runNow(input: SearchInput): void {
		const plan = planSearch(input, true);
		if (plan.kind !== 'run') return;
		// The very same request is already walking the disk: a repeated Enter must not
		// cancel and restart it.
		if (this.running !== null && this.running === requestKey(input, plan.branches)) return;
		this.stop();
		this.launch(input, plan);
	}

	/** Popup closed or scope emptied: no pending timer, nothing left running. */
	stop(): void {
		clearTimeout(this.timer);
		this.timer = undefined;
		// Invalidate first, so whatever the running request reports from here on is stale.
		this.seq++;
		const stops = this.stops;
		this.stops = [];
		this.running = null;
		for (const stop of stops) stop();
	}

	/** The current request settled on its own: nothing is left to stop for it. */
	finish(seq: number): void {
		if (seq !== this.seq) return;
		this.stops = [];
		this.running = null;
	}

	private launch(input: SearchInput, plan: RunnablePlan): void {
		this.timer = undefined;
		const seq = ++this.seq;
		this.running = requestKey(input, plan.branches);
		this.stops = this.hooks.start(
			seq,
			plan.branches,
			plan.kind === 'namesOnly' ? { kind: 'textNeedsMore', min: plan.min } : null
		);
	}
}
