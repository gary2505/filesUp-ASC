export type DraftStatus = 'clean' | 'unsaved' | 'saving' | 'saved' | 'failed';

export class DraftAutosave {
	private debounce?: ReturnType<typeof setTimeout>;
	private deadline?: ReturnType<typeof setTimeout>;
	private writing: Promise<boolean> | null = null;
	private persisted: number;
	private paused = false;
	revision: number;

	constructor(
		revision: number,
		private readonly write: (revision: number) => Promise<void>,
		private readonly report: (status: DraftStatus) => void
	) {
		this.revision = this.persisted = revision;
	}

	change(boundary = false): void {
		this.revision++;
		if (this.paused) return;
		if (!this.writing) this.report('unsaved');
		this.schedule(boundary ? 500 : 1500);
	}

	private schedule(delay: number): void {
		clearTimeout(this.debounce);
		this.debounce = setTimeout(() => void this.flush(), delay);
		this.deadline ??= setTimeout(() => void this.flush(), 15000);
	}

	private cancelTimers(): void {
		clearTimeout(this.debounce);
		clearTimeout(this.deadline);
		this.debounce = this.deadline = undefined;
	}

	async flush(): Promise<boolean> {
		this.cancelTimers();
		const target = this.revision;
		while (!this.paused && this.persisted < target) {
			if (!this.writing) {
				const revision = this.revision;
				this.report('saving');
				this.writing = Promise.resolve().then(() => this.write(revision)).then(() => {
					this.persisted = revision;
					this.report(revision === this.revision ? 'saved' : 'unsaved');
					return true;
				}, () => {
					this.report('failed');
					if (!this.paused) this.schedule(1500);
					return false;
				}).finally(() => { this.writing = null; });
			}
			if (!await this.writing) return false;
		}
		return true;
	}

	async pause(): Promise<void> {
		this.paused = true;
		this.cancelTimers();
		await this.writing;
	}

	resume(): void {
		this.paused = false;
		if (this.persisted !== this.revision) this.schedule(1500);
	}
}
