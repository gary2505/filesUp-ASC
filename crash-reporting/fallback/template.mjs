import { existsSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { createHash } from 'node:crypto';

/**
 * Writes the crash-recovery-instrumented HTML shell SvelteKit serves, inlined
 * into the checked-in template and copied to the default `src/app.html` path
 * (`kit.files.appTemplate` is deprecated, so the default location is the only
 * hook left). Skips the write when the content is unchanged — this runs on
 * every config load and a rewritten mtime would churn watchers.
 */
export function createRecoveryTemplate(
	root,
	configuration = {},
	outputPath = resolve(root, 'src/app.html')
) {
	const source = readFileSync(resolve(root, 'src/app.template.html'), 'utf8');
	const fallback = resolve(root, 'crash-reporting/fallback');
	const shell = readFileSync(resolve(fallback, 'shell.js'), 'utf8');
	const styles = readFileSync(resolve(fallback, 'styles.css'), 'utf8');
	const view = readFileSync(resolve(fallback, 'view.html'), 'utf8');
	const pkg = JSON.parse(readFileSync(resolve(root, 'package.json'), 'utf8'));
	const localeRoot = resolve(root, 'src/lib/features/languages');
	const localeMeta = resolve(localeRoot, '_meta.json');
	const localeCatalogs = {};
	if (existsSync(localeMeta)) {
		for (const { code } of JSON.parse(readFileSync(localeMeta, 'utf8')).languages) {
			const catalog = JSON.parse(readFileSync(resolve(localeRoot, code + '.json'), 'utf8'));
			localeCatalogs[code] = Object.fromEntries(
				Object.entries(catalog).filter(([key]) => key.startsWith('ui.recovery.boot.'))
			);
		}
	}
	const config = {
		appId: 'filesup',
		buildId: process.env.FILESUP_BUILD_ID || pkg.version,
		email: 'filesupSupport@gmail.com',
		localeCatalogs,
		...configuration
	};
	const serializedConfig = JSON.stringify(config).replace(/</g, '\\u003c');
	// Static prerendered hosts use CSP hashes; nonce placeholders require SSR.
	const nonce = configuration.nonce === true ? ' nonce="%sveltekit.nonce%"' : '';
	const script = shell
		.replace('/* FILESUP_RECOVERY_CONFIG */ {}', () => serializedConfig)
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
	const html = source
		.replace(marker, () => '<script' + nonce + '>\n' + script + '\n</script>')
		.replace('<!-- filesup:recovery-style -->', '<style' + nonce + '>\n' + styles + '\n</style>')
		.replace('<!-- filesup:recovery-view -->', view);
	if (existsSync(target) && readFileSync(target, 'utf8') === html) return target;
	mkdirSync(dirname(target), { recursive: true });
	writeFileSync(target, html);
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
