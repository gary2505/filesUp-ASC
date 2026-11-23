import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { createHash } from 'node:crypto';

/** Inline the independent recovery sources before generated imports, without duplicating them. */
export function createRecoveryTemplate(
	root,
	configuration = {},
	outputPath = resolve(root, '.svelte-kit/recovery-app.html')
) {
	const source = readFileSync(resolve(root, 'src/app.html'), 'utf8');
	const fallback = resolve(root, 'crash-reporting/fallback');
	const shell = readFileSync(resolve(fallback, 'shell.js'), 'utf8');
	const styles = readFileSync(resolve(fallback, 'styles.css'), 'utf8');
	const view = readFileSync(resolve(fallback, 'view.html'), 'utf8');
	const pkg = JSON.parse(readFileSync(resolve(root, 'package.json'), 'utf8'));
	const config = {
		appId: 'filesup',
		buildId: process.env.FILESUP_BUILD_ID || pkg.version,
		email: 'filesupSupport@gmail.com',
		...configuration
	};
	const serializedConfig = JSON.stringify(config).replace(/</g, '\\u003c');
	// Static prerendered hosts use CSP hashes; nonce placeholders require SSR.
	const nonce = configuration.nonce === true ? ' nonce="%sveltekit.nonce%"' : '';
	const script = shell
		.replace('/* FILESUP_RECOVERY_CONFIG */ {}', serializedConfig)
		.replace(/<\/script/gi, '<\\/script');
	const marker = '<!-- filesup:recovery-shell -->';
	if (
		!source.includes(marker) ||
		source.indexOf(marker) > source.indexOf('%sveltekit.head%') ||
		!source.includes('<!-- filesup:recovery-style -->') ||
		!source.includes('<!-- filesup:recovery-view -->')
	) {
		throw new Error(
			'The recovery sources must be present and the shell must precede generated application imports.'
		);
	}
	const target = outputPath;
	mkdirSync(dirname(target), { recursive: true });
	writeFileSync(
		target,
		source
			.replace(marker, '<script' + nonce + '>\n' + script + '\n</script>')
			.replace('<!-- filesup:recovery-style -->', '<style' + nonce + '>\n' + styles + '\n</style>')
			.replace('<!-- filesup:recovery-view -->', view)
	);
	return target;
}

/** Add these exact hashes to an existing host CSP; never relax it with unsafe-inline. */
export function getRecoveryCspHashes(templatePath) {
	const template = readFileSync(templatePath, 'utf8');
	const hash = (tag) => {
		const content = template.match(new RegExp('<' + tag + '[^>]*>([\\s\\S]*?)</' + tag + '>'))?.[1];
		if (content === undefined) throw new Error('Missing inline recovery ' + tag);
		return 'sha256-' + createHash('sha256').update(content).digest('base64');
	};
	return { script: hash('script'), style: hash('style') };
}
