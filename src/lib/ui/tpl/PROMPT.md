# Prompt for maintaining shared UI templates

You are working in fractalApp. Read the root `AGENT.md` and follow its scope, approval, and verification rules. Use this prompt when the requested change belongs in `src/lib/ui/tpl/` and its workshop examples.

1. Open `src/lib/ui/examples/registry.ts` and find the closest runnable example. Read its adjacent template contract in `src/lib/ui/tpl/`, then inspect the template source and app callers as needed. Reuse or extend an existing template when its semantics and public API fit.
2. **Add a template.** Create `src/lib/ui/tpl/<name>.svelte` and `<name>.contract.md`. Document the public import, props and defaults, bindings, events, snippets, and keyboard and accessibility behavior. Add `src/lib/ui/examples/<name>-example.svelte` and register it in `registry.ts` under `group: 'tpl'` with a stable ID, title, description, short usage note, and component import.
3. **Edit a template.** Check current callers and preserve their behavior and public API unless the requested change requires a migration. Update affected callers, the Markdown contract, existing JSON metadata where applicable, and the workshop example and registry note together.
4. **Remove a template.** Find app imports, type exports, examples, and documentation that depend on it. Migrate or remove those usages within the approved scope, then remove the retired template, its owned contract and example, and the matching registry entry and import. Keep shared helpers that still have callers.

Use native HTML behavior, Svelte 5 runes, and the project's DaisyUI conventions. Require a stable instance ID and derive unique descendant IDs. Keep shared focus and interaction logic inside the template. Keep fixtures prop-free with local state, stable `ex-` IDs, and English fixture text. Fixtures may use shared templates, Svelte types, and local example helpers. They must be safe to run without app state, persistence, or native calls.

Run `pnpm check` from the project root. Run `pnpm dev:web` and verify the affected examples at `http://127.0.0.1:1420/dev/workshop`, including relevant keyboard interactions and unique IDs in Grid view. For an edit or removal, also verify the affected app callers and report the checks you ran.
