// 🔍 SEARCH: "markdown render" - shared markdown-it renderer for the document view system.
// markdown-it@14 is a installed dependency; the old "dependency issues" note in
// P3-preview.svelte was stale — this is the single rendering entry point now.
//
// CRITICAL for next agent:
// 1) Keep `html: false` — rendered markdown is injected via {@html} into the app DOM;
//    raw HTML in the file must stay escaped (XSS).
// 2) markdown-it blocks javascript:/vbscript: link targets by default (validateLink).
import MarkdownIt from 'markdown-it';

const md = new MarkdownIt({
	html: false,
	linkify: true,
	breaks: true
});

/** Render markdown source to HTML (safe: raw HTML escaped, dangerous links blocked). */
export function renderMarkdown(source: string): string {
	return md.render(source ?? '');
}

/**
 * Inject a `<base href>` into an HTML document string so relative sub-resources
 * (images, stylesheets) resolve against the file's directory when the document is
 * displayed via iframe srcdoc. Falls back to prepending the tag for fragments.
 */
export function injectBaseHref(html: string, href: string): string {
	const tag = `<base href="${href.replace(/"/g, '%22')}">`;
	if (/<head[^>]*>/i.test(html)) return html.replace(/<head[^>]*>/i, (m) => m + tag);
	if (/<html[^>]*>/i.test(html)) return html.replace(/<html[^>]*>/i, (m) => m + tag);
	return tag + html;
}
