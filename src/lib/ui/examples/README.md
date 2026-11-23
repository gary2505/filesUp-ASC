# Shared UI examples

Start with [the registry](./registry.ts) and open the example for the template you need. Copy the public imports, props, snippets, binding and instance ID pattern. Feature code imports the templates directly and supplies its own state, localized strings and actions.

Read the adjacent `src/lib/ui/tpl/<name>.contract.md` for options the example leaves out. Existing JSON contracts remain repository metadata. Consult the template source when the example and contract leave a question open. Keep focus, drag and dialog plumbing inside the shared templates.

## Agent guides

Open the guide for your task and give its Markdown prompt to your AI coding agent.

- [Maintaining shared UI templates](../tpl/PROMPT.md) covers adding, editing, and removing shared templates, contracts, and workshop examples.
- [Using shared UI in fractalApp](./Agent.md) covers adding, editing, and removing UI in app features by following the workshop examples.

Run `pnpm dev:web` from the project root and open `http://127.0.0.1:1420/dev/workshop`. Search matches titles and descriptions. Example links use `#ex-<id>` and Grid view uses `#grid`. The grid renders all matching examples. Switching examples resets their local state. Production redirects the workshop URL to `/`.

When adding a template example, keep its state local, give it no props, use stable `ex-` IDs and import only shared templates, Svelte types or helpers from this directory. Use English fixture labels. Add its contract and registry entry, including a short Markdown paragraph with optional inline code for the workshop note. Run `pnpm check` and try its interactions in the workshop. When changing a template API, update the affected examples and contracts together.
