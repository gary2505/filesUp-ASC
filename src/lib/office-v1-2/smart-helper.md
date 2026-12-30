# Smart helper

## First principles

Keep the selection visible and make the next action one click away. The Office canvas draws its own highlights. The hidden textarea receives keyboard input, while the workspace owns the selection and revision.

| Context | Default | More Actions |
| --- | --- | --- |
| Selected text or a whole paragraph | Bold, Italic, Copy | Cut, Delete, Show automatically |
| Range spanning paragraphs | Copy | Cut, Delete, Show automatically |
| Read-only range already selected | Copy | Show automatically |
| Caret, empty selection or preview without selection | Hidden | |
| Special content | Use the same rules for supported text ranges | Follow session capabilities |

The surface exposes paragraph offsets and plain text. It has no independent block selection or table, comment or code classification. A whole paragraph is a text range. The backend requires an ordered single-paragraph range for formatting. Missing run data hides formatting. Conflicting values and inherited italic with unknown effective state use mixed. A mixed toggle applies the format.

## Steelman

A persistent toolbar would make font, list and paragraph commands easier to discover. The current edit contract offers bold and italic. Keep those close to the text and group destructive actions below the ellipsis. Existing paste events supply clipboard data on demand. Font family, size, alignment, indentation, spacing, styles, lists, comments, format cloning, clearing and block manipulation need additional editor support.

## Red team

The helper waits for pointer release. It measures the rendered highlights and tries above, then below, with a six-pixel gap. It hides when neither position fits. Scroll and resize trigger a fresh measurement. Pointer activation preserves textarea focus. Shift+F10 opens and focuses the first button. Tab and Shift+Tab navigate, Enter and Space activate, and Escape returns focus. Outside clicks, typing and collapsed selections dismiss the helper. The automatic setting lasts for the mounted editor. Native titles, localized labels, pressed states and visible focus support keyboard use. The popover has no motion.

Clipboard access requires an explicit click or key activation. Failed writes suppress clipboard actions. Cut waits for a successful write. The workspace checks the captured surface again inside its queue before editing. Formatting restores the original selection direction. Delete uses the existing text transaction. Both use native history.

## To do

- [x] Verify the surface model, command constraints and shared Button contract.
- [x] Test range ordering, mixed values, read-only gating and placement in smart-helper.ts.
- [x] Connect smart-helper.svelte to office-page.svelte and localize controls.
- [x] Exercise keyboard focus, clipboard denial, stale edits and undo/redo with the workspace test double.
- [ ] Verify live WebView behavior with zoom, multi-page ranges, clipboard permissions and native history.
