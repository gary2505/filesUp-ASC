import { invokeOp } from '$lib/tauri/invoke-op';

export async function exportPng(path: string, image: Blob, existsMessage: string) {
	const base64Data = await new Promise<string>((resolve, reject) => {
		const reader = new FileReader();
		reader.onload = () => resolve(String(reader.result).split(',')[1]);
		reader.onerror = () => reject(reader.error);
		reader.readAsDataURL(image);
	});
	if (await invokeOp<boolean>('path_exists', { path }).promise) throw new Error(path + ' — ' + existsMessage);
	await invokeOp('save_file_base64', { path, base64Data }).promise;
}

export async function printPages(indices: number[], render: (index: number) => Promise<Blob>) {
	const frame = document.createElement('iframe');
	frame.style.cssText = 'position:fixed;width:1px;height:1px;opacity:0;pointer-events:none';
	document.body.append(frame);
	const urls: string[] = [];
	function dispose() {
		frame.remove();
		urls.forEach(url => URL.revokeObjectURL(url));
	}
	try {
		const doc = frame.contentDocument!;
		doc.body.style.margin = '0';
		for (const index of indices) {
			const image = doc.createElement('img');
			image.style.cssText = 'display:block;width:100%;height:100vh;object-fit:contain;break-inside:avoid';
			image.src = URL.createObjectURL(await render(index));
			urls.push(image.src);
			doc.body.append(image);
			await image.decode();
		}
		frame.contentWindow!.addEventListener('afterprint', dispose, { once: true });
		frame.contentWindow!.print();
	} catch (error) {
		dispose();
		throw error;
	}
}
