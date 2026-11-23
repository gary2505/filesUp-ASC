import { llog } from '$lib/system/logging/llog';

/* LLOG-T:TYP:start */
// Temporary typing investigation. Record timings/lengths, never document or input text.
let sequence = 0;
// Opt-in diagnostics must not add logging IPC and observers to normal typing.
const enabled = import.meta.env.DEV && typeof location !== 'undefined'
	&& new URLSearchParams(location.search).has('officeTypingTrace');

export function officeTracePoint(event: string, scope: string, context: string, note = ''): void {
	if (!enabled) return;
	llog('OF', event, context.replace(/[|\r\n]/g, ' '), `T:TYP scope=${scope} t=${performance.now().toFixed(1)} ${note}`.replace(/[|\r\n]/g, ' '));
}

export function officeTrace(scope: string, context: string, note = '', event = 'TSTA') {
	if (!enabled) return () => {};
	const id = ++sequence;
	const started = performance.now();
	let previous = started;
	const checkpoint = (next: string, detail = '') => {
		const now = performance.now();
		officeTracePoint(next, scope, context, `id=${id} ms=${(now - started).toFixed(1)} stepMs=${(now - previous).toFixed(1)} ${detail}`);
		previous = now;
	};
	checkpoint(event, note);
	return checkpoint;
}

export function monitorOfficeTyping(input: HTMLTextAreaElement, context: string): () => void {
	if (!enabled) return () => {};
	let lastInput = -Infinity;
	let frame = 0;
	let observer: PerformanceObserver | null = null;
	const record = (event: Event) => {
		if (input.readOnly) return;
		const now = performance.now();
		lastInput = now;
		const timestamp = event.timeStamp > performance.timeOrigin ? event.timeStamp - performance.timeOrigin : event.timeStamp;
		const detail = event instanceof InputEvent
			? `type=${event.inputType} units=${event.data?.length ?? 0} composing=${event.isComposing}`
			: event instanceof KeyboardEvent
				? `key=${/^(Arrow(Left|Right|Up|Down)|Backspace|Delete|Enter|Tab|Escape|Home|End|PageUp|PageDown|Shift|Control|Alt|Meta|Dead|Process|Unidentified)$/.test(event.key) ? event.key : 'character'} repeat=${event.repeat} composing=${event.isComposing}`
				: `units=${event instanceof CompositionEvent ? event.data.length : 0}`;
		officeTracePoint('TINP', 'input', context, `event=${event.type} eventLagMs=${Math.max(0, now - timestamp).toFixed(1)} ${detail}`);
		if (!frame) frame = requestAnimationFrame(() => {
			frame = 0;
			officeTracePoint('TFRM', 'input-frame', context, `from=${now.toFixed(1)} ms=${(performance.now() - now).toFixed(1)}`);
		});
	};
	const events = ['keydown', 'beforeinput', 'input', 'compositionstart', 'compositionend', 'paste', 'cut'];
	for (const event of events) input.addEventListener(event, record, { capture: true, passive: true });
	if (typeof PerformanceObserver !== 'undefined' && PerformanceObserver.supportedEntryTypes.includes('longtask')) {
		observer = new PerformanceObserver((list) => {
			for (const entry of list.getEntries()) {
				if (entry.startTime <= lastInput + 2000 && entry.startTime + entry.duration >= lastInput) {
					officeTracePoint('TLAG', 'main-thread', context, `start=${entry.startTime.toFixed(1)} ms=${entry.duration.toFixed(1)}`);
				}
			}
		});
		observer.observe({ entryTypes: ['longtask'] });
	}
	return () => {
		for (const event of events) input.removeEventListener(event, record, true);
		cancelAnimationFrame(frame);
		observer?.disconnect();
	};
}

export function officeTypingImage(node: HTMLImageElement, initial: { context: string; key: string; page: number }) {
	if (!enabled) return { update(_next: typeof initial) {} };
	let options = initial;
	let trace = officeTrace('image', options.context, `key=${options.key} page=${options.page}`);
	let loaded = false;
	let frame = 0;
	const load = () => {
		loaded = true;
		trace('TEND', `key=${options.key} page=${options.page} width=${node.naturalWidth} height=${node.naturalHeight}`);
		frame = requestAnimationFrame(() => {
			trace('TFRM', `key=${options.key} page=${options.page}`);
			frame = requestAnimationFrame(() => trace('TPNT', `key=${options.key} page=${options.page}`));
		});
	};
	const error = () => trace('TFLR', `key=${options.key} page=${options.page} reason=image-load`);
	node.addEventListener('load', load);
	node.addEventListener('error', error);
	return {
		update(next: typeof initial) {
			if (next.key === options.key && next.page === options.page && next.context === options.context) return;
			if (!loaded) trace('TGRD', `key=${options.key} page=${options.page} reason=superseded`);
			cancelAnimationFrame(frame);
			options = next;
			loaded = false;
			trace = officeTrace('image', options.context, `key=${options.key} page=${options.page}`);
		},
		destroy() {
			cancelAnimationFrame(frame);
			node.removeEventListener('load', load);
			node.removeEventListener('error', error);
		}
	};
}
/* LLOG-T:TYP:end */
