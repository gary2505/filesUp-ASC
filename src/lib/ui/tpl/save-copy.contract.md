# Save Copy contract

Import `SaveCopyDialog` from `$lib/ui/tpl/save-copy.svelte`. See the [example](../examples/save-copy-example.svelte).

A reusable "Save a copy" dialog: file icon tile + title + subtitle header, File name input with a
decorative extension suffix, File format Select with per-item icons, a Save-to folder trigger with a
caller-supplied dropdown and a Browse button, and a Cancel / Save footer. The template owns the
layout chrome only — the caller owns every string, the folder rows and all save logic.

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Instance ID; every element ID derives from it (`${id}-name`, `${id}-format`, `${id}-folder-trigger`, `${id}-folder-list`, `${id}-browse`, `${id}-cancel`, `${id}-save`, `${id}-close`, `${id}-error`, …). |
| `open` | `boolean` | `false` | Bindable with `bind:open`. |
| `title` | `string` | Required | Visible heading. Popup also uses it as the accessible (sr-only) dialog title. |
| `subtitle` | `string` | `''` | Muted line under the title. |
| `closeLabel` | `string` | `'Close'` | Accessible label and tooltip for the header ✕. |
| `nameLabel` | `string` | Required | Label above the file-name input. |
| `name` | `string` | `''` | Bindable file name (no extension). |
| `extension` | `string` | `''` | Decorative input suffix, e.g. `".pdf"`. Never part of the value. |
| `nameError` | `string` | `''` | Validation message under the input; wired via `aria-describedby` and `role="alert"`. Takes precedence over `nameWarning`. |
| `nameWarning` | `string` | `''` | Soft warning under the input (`text-warning`, `role="alert"`, wired via `aria-describedby` when `nameError` is empty) — e.g. "File exists. Select a different name.". Purely informational; combine with `saveDisabled` at the call site if it must block saving. |
| `nameChecking` | `boolean` | `false` | Disables the input and shows a small spinner beside the label (async uniqueness checks). |
| `formatLabel` | `string` | Required | Label above the format Select. |
| `formatAriaLabel` | `string` | Required | Accessible name for the Select trigger. |
| `formats` | `readonly { value: string; label: string; disabled?: boolean; icon?: string }[]` | Required | Format options; `icon` is a filled-outline SVG path (IconService style) shown in the option row and the trigger. |
| `format` | `string` | `''` | Bindable selected format value. |
| `onformat` | `(value: string) => void` | Omitted | Receives the new format value after assignment. |
| `formatSearchable` | `boolean` | `false` | Renders the format control as an in-dialog dropdown panel with a search row instead of the portaled Select. Intended for long format lists; selection reports through `onformat`. |
| `formatSearchLabel` | `string` | `''` | Accessible name for the search input (falls back to `formatAriaLabel`). |
| `formatSearchPlaceholder` | `string` | `''` | Placeholder text for the search input. |
| `saveToLabel` | `string` | Required | Label above the folder row. |
| `folderLabel` | `string` | Required | Folder trigger display text (e.g. "Original folder" or a shortened path). |
| `folderTitle` | `string` | `''` | Tooltip for the folder trigger; pass the full path. |
| `folderMenu` | `Snippet<[close: () => void]>` | Required | Rows inside the folder dropdown. **Each row must call the provided `close()` after selecting**, otherwise the list stays open. |
| `browseLabel` | `string` | Required | Label for the Browse button (opens the OS folder picker via `onbrowse`). |
| `onbrowse` | `() => void` | Omitted | Browse button callback. |
| `cancelLabel` | `string` | Required | Footer cancel button label. |
| `saveLabel` | `string` | Required | Footer save button label. |
| `saving` | `boolean` | `false` | Save button loading state (spinner, disables activation). |
| `saveDisabled` | `boolean` | `false` | Extra caller-side disable conditions for the Save button. |
| `error` | `string` | `''` | Save failure text shown above the footer buttons (`role="alert"`). |
| `banner` | `Snippet` | Omitted | Caller content between the format row and the Save-to row (e.g. an OCR warning). |
| `warning` | `{ level: 'minor' \| 'loss'; text: string; detailsLabel: string; detailsTitle?: string; detailsSummary: string; details: { message: string; part?: string \| null }[]; confirmLegend?: string; confirmLabel?: string } \| null` | `null` | Conditional compatibility warning row between the banner and Save to. `'minor'` renders a warning-tinted notice; `'loss'` renders an error-tinted notice plus a confirmation checkbox — Save stays disabled until it is checked. The triangle button (tooltip/aria = `detailsLabel`) opens an anchored popup titled `detailsTitle ?? detailsLabel` showing `detailsSummary` above the `details` list; each row's optional `part` renders as a muted line under the message. Pass `null`/omit to hide the row entirely. |
| `advanced` | `Snippet` | Omitted | Collapsible section rendered after Save to. The template owns the toggle header (`advancedLabel` + chevron) and a `grid-cols-2` body; open by default. |
| `advancedLabel` | `string` | `''` | Header label for the collapsible section. |
| `onclose` | `(reason: CloseReason) => void` | Omitted | Called for every close — escape, cancel, header ✕, programmatic `open = false`. Reset caller state here. |
| `onsave` | `() => void \| Promise<void>` | Required | Save button callback. Errors belong to the caller's `error` state, not exceptions. |
| `layer` | `number` | Omitted | Passthrough for the Popup stacking level; pass the value your workspace requires. |
| `width` | `string` | `'640px'` | Initial dialog width, bounded by the viewport. |

## Behavior notes

- The dialog renders with Popup `hideHeader`; the header row is the drag handle
  (`data-popup-drag-handle`) and the ✕ drives `requestClose('close-button')`. Outside clicks do
  **not** dismiss the dialog; Escape, Cancel and ✕ do, all reported through `onclose`.
- The format Select's portaled listbox stacks above the dialog automatically
  (`layer + 20` when `layer` is supplied).
- The file-name input receives initial focus with its text selected (`initialFocus` +
  `selectInitialValue`), unless `nameChecking` disables it on open.
- The folder dropdown is part of the template: the trigger toggles it, clicks outside close it,
  and `folderMenu` renders the rows. Row markup is caller-owned — use the shared row classes
  (`w-full px-3 py-1.5 text-left hover:bg-base-200 cursor-pointer truncate`) for consistency.
- The header, labels, inputs, buttons and icons all come from the tpl primitives — do not
  re-implement them at the call site.
- The warning details popup shares the format Select's stacking level (`layer + 20` when
  `layer` is supplied) so it opens above the dialog. The loss-acceptance checkbox resets on
  every reopen and whenever the caller passes a new `warning` object (e.g. after a format
  change).
