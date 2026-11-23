# Prompt for using shared UI in fractalApp

You are adding, editing, or removing an element or component in fractalApp. Read the root `AGENT.md` first. Use the workshop examples as the reference for wiring shared templates into the feature.

1. Start with `src/lib/ui/examples/registry.ts` and open the matching example. Follow its public template import, props, bindings, callbacks, snippets, and instance ID pattern. Read `src/lib/ui/tpl/<name>.contract.md` for details the example omits. Inspect template source if a question remains.
2. **Add an element or component.** Import the shared template from `$lib/ui/tpl/` into the feature. Supply feature-owned state, localized labels, stable IDs, and callbacks. Reuse the template's native keyboard and focus behavior. Keep workshop fixture state and sample data inside the workshop.
3. **Edit an element or component.** Find the existing feature caller and compare its usage with the example and contract. Update the caller within the requested scope. Check that bindings, callbacks, focus, disabled states, and surrounding feature behavior still work. Use `src/lib/ui/tpl/PROMPT.md` if the shared API itself needs to change.
4. **Remove an element or component.** Remove the feature instance and clean up its unused imports, local state, event handlers, and labels. Check whether the shared template has other callers before proposing its retirement. Use `src/lib/ui/tpl/PROMPT.md` for an approved shared removal.

Run `pnpm check` and verify the affected behavior in the app, including keyboard access and accessible labels. Use `http://127.0.0.1:1420/dev/workshop` to compare the feature's use with the runnable example. Report the files changed and the checks run.
