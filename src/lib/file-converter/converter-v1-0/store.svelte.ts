import { showSnackbar } from '$lib/features/ui/snackbar.store';
import { basename } from '$lib/shared/paths';
import { isTauriContext } from '$lib/shared/platform';
import { newRequestId } from '$lib/system/async/requestId';
import { get } from 'svelte/store';
import { _ } from 'svelte-i18n';
import { DEFAULT_PDF_DPI, extension, defaultSettings, isImage, isPdfImageExport, type ConversionPreset } from './formats';
import { bridge, type Addon, type Addons, type Capabilities, type Format, type InputFile, type Job, type Settings } from './service';

interface QueueFile extends InputFile {
	id: number;
	target: Format;
}

interface HistoryEntry {
	id: string;
	job: Job;
	outputs: string[];
	error?: string;
}

interface TargetMenu {
	paths: string[];
	anchorEl: HTMLElement | null;
	point: { x: number; y: number } | null;
	optionsInPreview: boolean;
	onSelect?: () => void;
}

const defaultAddons: Addons = { libreOffice: false, poppler: false, tesseract: false, ffmpeg: false };
const storageKey = 'filesup.converter.v1';
let loadVersion = 0;
let nextId = 0;
let initialized = false;
let jobs = Promise.resolve();

function errorText(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

function parent(path: string): string {
	const offset = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
	return path.slice(0, offset > 2 ? offset : offset + 1);
}

function pathKey(path: string) {
	return /^[a-z]:[\\/]|^\\\\/i.test(path) ? path.replaceAll('/', '\\').toLowerCase() : path;
}

class Converter {
	view = $state<'panel' | 'popup' | null>(null);
	expanded = $state(false);
	menu = $state.raw<TargetMenu | null>(null);
	files = $state<QueueFile[]>([]);
	addons = $state<Addons>({ ...defaultAddons });
	capabilities = $state.raw<Capabilities | null>(null);
	history = $state.raw<HistoryEntry[]>([]);
	historyOpen = $state(false);
	addonsOpen = $state(false);
	preset = $state.raw<ConversionPreset | null>(null);
	pending = $state(0);
	finished = $state(0);
	picking = $state(false);
	probing = $state(false);
	probeError = $state('');
	message = $state('');
	outputFolder = $state<string | null>(null);
	openOutput = $state(false);
	combine = $state(false);
	quality = $state(90);
	pdfDpi = $state<number | undefined>(DEFAULT_PDF_DPI);
	background = $state('#ffffff');
	pages = $state('');
	ocr = $state(false);
	private probe: Promise<void> | null = null;
	private queueVersion = 0;

	recent = $derived(this.history.find((entry) => !entry.error));
	canCombine = $derived(this.files.length > 1 && this.files.every((file) => isImage(file.path)));

	start() {
		if (initialized || !isTauriContext()) return;
		initialized = true;
		try {
			const saved = JSON.parse(localStorage.getItem(storageKey) ?? 'null');
			if (saved?.addons) this.addons = { ...defaultAddons, ...saved.addons };
			if (Array.isArray(saved?.history)) this.history = saved.history;
		} catch {
			// Files can still be converted if local storage is unavailable.
		}
		void this.refreshCapabilities();
	}

	private save() {
		try {
			localStorage.setItem(storageKey, JSON.stringify({ addons: this.addons, history: this.history }));
		} catch {
			// Keep the in-memory history when local storage is unavailable.
		}
	}

	refreshCapabilities() {
		const probe = this.loadCapabilities();
		this.probe = probe;
		return probe;
	}

	private async loadCapabilities() {
		const version = ++loadVersion;
		this.probing = true;
		this.probeError = '';
		try {
			const capabilities = await bridge.capabilities({ ...this.addons });
			if (version === loadVersion) this.capabilities = capabilities;
		} catch (error) {
			if (version === loadVersion) this.probeError = errorText(error);
		} finally {
			if (version === loadVersion) this.probing = false;
		}
	}

	setAddon(addon: Addon, enabled: boolean) {
		this.addons[addon] = enabled;
		this.save();
		void this.refreshCapabilities();
	}

	targets(path: string): Format[] {
		return this.capabilities?.targets[extension(path)] ?? [];
	}

	commonTargets(paths: string[]): Format[] {
		return paths.length
			? this.targets(paths[0]).filter((format) => paths.every((path) => this.targets(path).includes(format)))
			: [];
	}

	open(view: 'panel' | 'popup' = 'panel', paths: string[] = []) {
		this.start();
		if (initialized && !this.capabilities && !this.probing) void this.refreshCapabilities();
		this.view = view;
		this.message = '';
		if (paths.length) {
			this.preset = null;
			void this.add(paths);
		}
	}

	clearFiles() {
		this.queueVersion++;
		this.files = [];
		this.combine = false;
	}

	showMenu(menu: TargetMenu) {
		this.menu = menu;
	}

	async add(paths: string[]) {
		const version = this.queueVersion;
		const preset = this.preset;
		try {
			let probe: Promise<void> | null;
			do {
				probe = this.probe;
				await probe;
			} while (probe !== this.probe);
			if (version !== this.queueVersion) return;
			const files = await bridge.inputs(paths);
			if (version !== this.queueVersion) return;
			const existing = new Set(this.files.map((file) => pathKey(file.path)));
			let skipped = paths.length - files.length;
			for (const file of files) {
				const key = pathKey(file.path);
				if (existing.has(key)) continue;
				const supported = this.targets(file.path);
				const [target] = preset
					? (preset.targets[extension(file.path)] ?? []).filter((format) => supported.includes(format))
					: supported;
				if (!target) {
					skipped++;
					continue;
				}
				existing.add(key);
				this.files.push({ ...file, id: ++nextId, target });
			}
			this.message = skipped ? get(_)('converter.skipped', { values: { count: skipped } }) : '';
		} catch (error) {
			if (version === this.queueVersion) this.message = errorText(error);
		}
	}

	async pickFiles() {
		const version = this.queueVersion;
		this.picking = true;
		try {
			const paths = await bridge.pickFiles();
			if (version === this.queueVersion && paths.length) await this.add(paths);
		} catch (error) {
			if (version === this.queueVersion) this.message = errorText(error);
		} finally {
			this.picking = false;
		}
	}

	async pickOutputFolder() {
		try {
			const chosen = await bridge.pickFolder(this.outputFolder);
			if (chosen) this.outputFolder = chosen;
		} catch (error) {
			this.message = errorText(error);
		}
	}

	useRecent() {
		if (!this.recent) return;
		const { settings, combine } = this.recent.job;
		this.quality = settings.quality;
		this.pdfDpi = settings.pdfDpi ?? DEFAULT_PDF_DPI;
		this.background = `#${settings.background.map((channel) => channel.toString(16).padStart(2, '0')).join('')}`;
		this.pages = settings.pages;
		this.ocr = settings.ocr && !!this.capabilities?.ocr;
		this.outputFolder = settings.outputFolder;
		this.combine = combine && this.canCombine;
		for (const file of this.files) {
			if (this.targets(file.path).includes(settings.target)) file.target = settings.target;
		}
	}

	private settingsFor(target: Format, path: string): Settings {
		const color = Number.parseInt(this.background.slice(1), 16);
		const fromPdf = extension(path) === 'pdf';
		return {
			target,
			quality: this.quality,
			pdfDpi: isPdfImageExport(path, target) ? this.pdfDpi : undefined,
			background: [(color >> 16) & 255, (color >> 8) & 255, color & 255],
			outputFolder: this.outputFolder,
			pages: fromPdf ? this.pages : '',
			ocr: fromPdf && ['docx', 'odt', 'txt'].includes(target) && !!this.capabilities?.ocr && this.ocr
		};
	}

	runPanel() {
		const addons = { ...this.addons };
		const combine = this.combine && this.canCombine;
		const work: Job[] = combine
			? [{ paths: this.files.map((file) => file.path), settings: this.settingsFor('pdf', this.files[0].path), addons, combine }]
			: this.files.map(({ path, target }) => ({ paths: [path], settings: this.settingsFor(target, path), addons, combine }));
		this.enqueue(work, this.openOutput);
	}

	quick(paths: string[], target: Format) {
		const addons = { ...this.addons };
		this.enqueue(paths.map((path) => ({
			paths: [path], settings: defaultSettings(target), addons, combine: false
		})));
	}

	retry(entry: HistoryEntry) {
		this.enqueue([{ ...entry.job, addons: { ...this.addons } }]);
	}

	showHistory() {
		this.open(this.view === 'panel' ? 'panel' : 'popup');
		this.historyOpen = true;
	}

	async act(action: 'open' | 'reveal', path: string) {
		try {
			await bridge[action](path);
		} catch (error) {
			showSnackbar({ message: errorText(error), kind: 'error' });
		}
	}

	private enqueue(work: Job[], openOutput = false) {
		if (!work.length) return;
		if (!this.pending) this.finished = 0;
		this.pending += work.length;
		jobs = jobs.then(async () => {
			const results: HistoryEntry[] = [];
			for (const job of work) {
				const id = newRequestId();
				let entry: HistoryEntry;
				try {
					const outputs = await bridge.run(job);
					entry = { id, job, outputs };
				} catch (error) {
					entry = { id, job, outputs: [], error: errorText(error) };
				}
				results.push(entry);
				this.history = [entry, ...this.history].slice(0, 30);
				this.save();
				this.pending--;
				this.finished++;
			}
			this.report(results, openOutput);
		});
	}

	private report(results: HistoryEntry[], openOutput: boolean) {
		const t = get(_);
		const outputs = results.flatMap((entry) => entry.outputs);
		const failed = results.filter((entry) => entry.error);
		const folders = [...new Set(outputs.map(parent))];
		if (folders.length) {
			window.dispatchEvent(new CustomEvent('filesup:refresh-folders', { detail: { folders, source: 'converter' } }));
		}
		if (openOutput && outputs[0]) void this.act('reveal', outputs[0]);
		if (failed.length) {
			showSnackbar({
				kind: 'error',
				message: results.length === 1
					? failed[0].error!
					: `${t('converter.failedSummary', { values: { count: failed.length } })} ${t('converter.savedSummary', { values: { count: outputs.length } })}`,
				actionLabel: t('converter.historyAction'),
				onAction: () => this.showHistory(),
				timeoutMs: 7000
			});
			return;
		}
		const [first] = outputs;
		if (!first) return;
		const single = outputs.length === 1;
		const summary = results[0].job.combine
			? t('converter.summaryImages', { values: { count: results[0].job.paths.length, name: basename(first) } })
			: `${basename(results[0].job.paths[0])} → ${basename(first)}`;
		showSnackbar({
			kind: 'success',
			message: single
				? `${t('converter.complete')}\n${summary}\n${results[0].job.settings.outputFolder ? t('converter.savedChosen') : t('converter.savedOriginal')}`
				: `${t('converter.complete')}\n${t('converter.savedFiles', { values: { count: outputs.length } })}`,
			actionLabel: single ? t('converter.openFile') : t('converter.historyAction'),
			onAction: () => single ? this.act('open', first) : this.showHistory(),
			secondaryAction: { label: t('converter.showInFolder'), run: () => this.act('reveal', first) },
			timeoutMs: 8500
		});
	}
}

export const converter = new Converter();
