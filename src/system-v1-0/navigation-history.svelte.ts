import type { SystemToolView } from './disk-usage-model';
import type { HomeView } from '$lib/features/sidepanel/p0-panels.svelte';

export const SYSTEM_NAVIGATION_HISTORY = Symbol('system-navigation-history');
const HISTORY_LIMIT = 10;

type HistoryEntry = { page: SystemToolView; fromHomepage?: boolean };

export class SystemNavigationHistory {
	#entries = $state.raw<HistoryEntry[]>([{ page: null }]);
	#index = $state(0);
	#canGoForwardFromHomepage = $state(false);
	#workspaceTrail = $state.raw<(HomeView | null)[]>([]);
	#returnToHomepage: () => void;

	constructor(returnToHomepage: () => void) {
		this.#returnToHomepage = returnToHomepage;
	}

	get current(): SystemToolView {
		return this.#entries[this.#index].page;
	}

	get backPage(): SystemToolView | 'homepage' | undefined {
		if (this.#index === 0) return undefined;
		if (this.#entries[this.#index].fromHomepage) return 'homepage';
		return this.#entries[this.#index - 1].page;
	}

	get forwardPage(): SystemToolView | undefined {
		return this.#entries[this.#index + 1]?.page;
	}

	get homepageForwardPage(): SystemToolView | undefined {
		return this.#canGoForwardFromHomepage ? this.forwardPage : undefined;
	}

	openWorkspace(from: HomeView | null, to: HomeView): void {
		if (from === to) return;
		const trail = this.#workspaceTrail;
		const previous = trail.at(-1) === from ? trail : [from];
		this.#workspaceTrail = [...previous, to].slice(-HISTORY_LIMIT);
	}

	workspaceBackPage(current: HomeView): HomeView | null | undefined {
		const trail = this.#workspaceTrail;
		return trail.at(-1) === current ? trail.at(-2) : undefined;
	}

	backFromWorkspace(current: HomeView): HomeView | null | undefined {
		const previous = this.workspaceBackPage(current);
		if (previous !== undefined) this.#workspaceTrail = this.#workspaceTrail.slice(0, -1);
		return previous;
	}

	open(page: SystemToolView, { fromHomepage = false } = {}): void {
		if (!fromHomepage && page === this.current) return;
		this.#entries = [...this.#entries.slice(0, this.#index + 1), { page, fromHomepage }].slice(-HISTORY_LIMIT);
		this.#index = this.#entries.length - 1;
		this.#canGoForwardFromHomepage = false;
	}

	move(step: -1 | 1): void {
		const index = this.#index + step;
		if (index < 0 || index >= this.#entries.length) return;
		const returnToHomepage = step === -1 && this.backPage === 'homepage';
		this.#index = index;
		this.#canGoForwardFromHomepage = returnToHomepage;
		if (returnToHomepage) this.#returnToHomepage();
	}
}
