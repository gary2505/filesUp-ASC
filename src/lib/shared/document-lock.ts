import { invokeOp } from '$lib/tauri/invoke-op';

export function documentAccess(path: string): Promise<boolean> {
	return invokeOp<boolean>('document_access', { path }, {
		opName: 'document.access', panel: 'P3', processType: 'other'
	}).promise;
}

export function pdfAccess(path: string): Promise<string | null> {
	return invokeOp<string | null>('pdf_access', { path }, {
		opName: 'pdf.access', panel: 'P3', processType: 'other'
	}).promise;
}

export function isDocumentArtifact(path: string): boolean {
	const name = path.split(/[\\/]/).pop() ?? '';
	return /^(?:\.~lock\.|~\$|\.filesup-office-)|(?:~|\.(?:tmp|temp|lock|lck))$/i.test(name);
}

// Schedule the next probe only after the previous probe and any reload finish.
export function watchDocumentLock(recheck: () => Promise<boolean>): () => void {
	let stopped = false;
	let timer: ReturnType<typeof setTimeout>;
	async function poll() {
		const ready = await recheck().catch(() => false);
		if (!stopped && !ready) timer = setTimeout(poll, 1500);
	}
	timer = setTimeout(poll, 1500);
	return () => {
		stopped = true;
		clearTimeout(timer);
	};
}
