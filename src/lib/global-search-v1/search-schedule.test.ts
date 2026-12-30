// src/lib/global-search-v1/search-schedule.test.ts
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import {
	NAMES_MIN_CHARS,
	SEARCH_DEBOUNCE_MS,
	TEXT_MIN_CHARS,
	SearchScheduler,
	planSearch,
	type SearchBranches,
	type SearchHint,
	type SearchInput
} from './search-schedule';

const text = (query: string): SearchInput => ({ query, text: true, names: false });
const names = (query: string): SearchInput => ({ query, text: false, names: true });
const both = (query: string): SearchInput => ({ query, text: true, names: true });

describe('planSearch: minimum length per branch', () => {
	it('text starts at 3 characters, names at 2', () => {
		expect(planSearch(text('ab'), false)).toEqual({ kind: 'tooShort', min: TEXT_MIN_CHARS });
		expect(planSearch(text('abc'), false)).toEqual({ kind: 'run', branches: { text: true, names: false } });
		expect(planSearch(names('a'), false)).toEqual({ kind: 'tooShort', min: NAMES_MIN_CHARS });
		expect(planSearch(names('ab'), false)).toEqual({ kind: 'run', branches: { text: false, names: true } });
	});

	it('both selected with 2 characters runs names only; text waits for Enter', () => {
		expect(planSearch(both('ab'), false)).toEqual({
			kind: 'namesOnly',
			min: TEXT_MIN_CHARS,
			branches: { text: false, names: true }
		});
		expect(planSearch(both('abc'), false)).toEqual({ kind: 'run', branches: { text: true, names: true } });
	});

	it('both selected with 1 character waits for the nearer names minimum', () => {
		expect(planSearch(both('a'), false)).toEqual({ kind: 'tooShort', min: NAMES_MIN_CHARS });
	});

	it('length applies to the trimmed query', () => {
		expect(planSearch(text('  ab  '), false)).toEqual({ kind: 'tooShort', min: TEXT_MIN_CHARS });
		expect(planSearch(text('  abc  '), false)).toEqual({ kind: 'run', branches: { text: true, names: false } });
	});

	it('Enter bypasses both minimums for every selected branch', () => {
		expect(planSearch(text('a'), true)).toEqual({ kind: 'run', branches: { text: true, names: false } });
		expect(planSearch(both('a'), true)).toEqual({ kind: 'run', branches: { text: true, names: true } });
	});

	it('an empty query never runs, with or without Enter', () => {
		expect(planSearch(text('   '), false)).toEqual({ kind: 'empty' });
		expect(planSearch(text('   '), true)).toEqual({ kind: 'empty' });
	});
});

type Started = { seq: number; branches: SearchBranches; hint: SearchHint | null; stops: Mock[] };

/** Scheduler wired to spies: one stop per started branch, as the popup provides it. */
function harness() {
	const started: Started[] = [];
	const holds: (SearchHint | null)[] = [];
	const scheduler = new SearchScheduler({
		start: (seq, branches, hint) => {
			const stops = [vi.fn()];
			if (branches.text && branches.names) stops.push(vi.fn());
			started.push({ seq, branches, hint, stops });
			return stops;
		},
		hold: (hint) => holds.push(hint)
	});
	return { scheduler, started, holds };
}

/** How many times each stop of a request was called. */
const stopsCalled = (req: Started): number[] => req.stops.map((stop) => stop.mock.calls.length);

describe('SearchScheduler', () => {
	beforeEach(() => {
		vi.useFakeTimers();
	});
	afterEach(() => {
		vi.useRealTimers();
	});

	it(`starts ${SEARCH_DEBOUNCE_MS} ms after the LAST change; every keystroke resets the timer`, () => {
		const { scheduler, started } = harness();
		scheduler.schedule(both('a'));
		scheduler.schedule(both('ab'));
		scheduler.schedule(both('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS - 1);
		expect(started).toHaveLength(0);
		vi.advanceTimersByTime(1);
		expect(started).toHaveLength(1);
		expect(started[0].branches).toEqual({ text: true, names: true });
	});

	it('cancels every branch of the running request before scheduling the replacement', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(both('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		expect(started).toHaveLength(1);

		scheduler.schedule(both('abcd'));
		// Stopped at once — not when the replacement starts 500 ms later.
		expect(stopsCalled(started[0])).toEqual([1, 1]);
		expect(scheduler.isStale(started[0].seq)).toBe(true);
		expect(started).toHaveLength(1);
	});

	it('late results, errors and completion handlers of a replaced request stay stale', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(text('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		const old = started[0].seq;

		scheduler.schedule(text('abcd'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		expect(scheduler.isStale(old)).toBe(true);
		expect(scheduler.isStale(started[1].seq)).toBe(false);
	});

	it('clearing the field cancels both branches, drops the timer and reports an empty hold', () => {
		const { scheduler, started, holds } = harness();
		scheduler.schedule(both('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);

		scheduler.schedule(both(''));
		expect(stopsCalled(started[0])).toEqual([1, 1]);
		expect(holds).toEqual([null]);
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
		expect(started).toHaveLength(1);
	});

	it('clearing the field while a timer is pending leaves nothing to start', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(text('abc'));
		scheduler.schedule(text(''));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
		expect(started).toHaveLength(0);
	});

	it('Enter while a timer is pending runs at once, and that timer never fires', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(both('abc'));
		vi.advanceTimersByTime(100);
		scheduler.runNow(both('abc'));
		expect(started).toHaveLength(1);
		expect(started[0].branches).toEqual({ text: true, names: true });
		// One press, one search per branch: the dropped debounce adds no second run.
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
		expect(started).toHaveLength(1);
	});

	it('Enter bypasses both minimums with one search per selected branch', () => {
		const { scheduler, started, holds } = harness();
		scheduler.runNow(both('a'));
		expect(started).toHaveLength(1);
		expect(started[0].branches).toEqual({ text: true, names: true });
		expect(started[0].hint).toBeNull();
		expect(stopsCalled(started[0])).toEqual([0, 0]);
		expect(holds).toEqual([]);
	});

	it('Enter starts the Text branch the automatic search was still holding', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(both('ab'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		expect(started[0].branches).toEqual({ text: false, names: true });
		expect(started[0].hint).toEqual({ kind: 'textNeedsMore', min: TEXT_MIN_CHARS });

		scheduler.runNow(both('ab'));
		expect(started).toHaveLength(2);
		expect(stopsCalled(started[0])).toEqual([1]);
		expect(started[1].branches).toEqual({ text: true, names: true });
		expect(started[1].hint).toBeNull();
	});

	it('Enter while the same request is already running does not restart it', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(both('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		scheduler.runNow(both('abc'));
		expect(started).toHaveLength(1);
		expect(stopsCalled(started[0])).toEqual([0, 0]);
	});

	it('Enter while a different request is running cancels it first', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(text('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		scheduler.runNow(both('abc'));
		expect(started).toHaveLength(2);
		expect(stopsCalled(started[0])).toEqual([1]);
		expect(scheduler.isStale(started[0].seq)).toBe(true);
		expect(started[1].branches).toEqual({ text: true, names: true });
	});

	it('Enter on an empty query does nothing', () => {
		const { scheduler, started, holds } = harness();
		scheduler.runNow(text('  '));
		expect(started).toHaveLength(0);
		expect(holds).toEqual([]);
	});

	it('a too-short query holds with the hint and starts nothing', () => {
		const { scheduler, started, holds } = harness();
		scheduler.schedule(text('ab'));
		expect(holds).toEqual([{ kind: 'tooShort', min: TEXT_MIN_CHARS }]);
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
		expect(started).toHaveLength(0);
	});

	it('shortening the query below the minimum cancels the request running for the longer one', () => {
		const { scheduler, started, holds } = harness();
		scheduler.schedule(text('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		scheduler.schedule(text('ab'));
		expect(stopsCalled(started[0])).toEqual([1]);
		expect(scheduler.isStale(started[0].seq)).toBe(true);
		expect(holds).toEqual([{ kind: 'tooShort', min: TEXT_MIN_CHARS }]);
	});

	it('rapid typing with both branches enabled: the next keystroke stops every running branch', () => {
		const { scheduler, started } = harness();
		let q = '';
		for (const ch of 'abcdefgh') {
			q += ch;
			scheduler.schedule(both(q));
			vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS + 100); // each pause is long enough to start
		}
		// Every query from "ab" on started exactly one request.
		const last = started.length - 1;
		expect(last).toBe('abcdefgh'.length - 2);
		started.forEach((req, i) => {
			// Replaced requests had each branch stopped exactly once; the last one still runs.
			expect(stopsCalled(req)).toEqual(req.stops.map(() => (i < last ? 1 : 0)));
			expect(scheduler.isStale(req.seq)).toBe(i < last);
		});
		expect(started[0].branches).toEqual({ text: false, names: true });
		expect(started[last].branches).toEqual({ text: true, names: true });
	});

	it('stop (popup closed) drops the timer and cancels the running branches', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(text('abc'));
		scheduler.stop();
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
		expect(started).toHaveLength(0);

		scheduler.schedule(both('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		scheduler.stop();
		expect(stopsCalled(started[0])).toEqual([1, 1]);
	});

	it('a settled request stays current until something replaces it', () => {
		const { scheduler, started } = harness();
		scheduler.schedule(text('abc'));
		vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
		const seq = started[0].seq;
		scheduler.finish(seq);
		expect(scheduler.isStale(seq)).toBe(false);
		// Finished: Enter is a fresh search again.
		scheduler.runNow(text('abc'));
		expect(started).toHaveLength(2);
	});
});
