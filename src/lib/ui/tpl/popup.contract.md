# Popup contract

Import `Popup` from `$lib/ui/tpl/popup.svelte`. See the [workshop example](../examples/popup-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique instance ID for the dialog and its derived element IDs. |
| `title` | `string` | Required | Accessible dialog title. Visually hidden with `hideHeader` or `thinHeader`. |
| `open` | `boolean` | `true` | Bindable with `bind:open`. Initialize to `false` for a closed popup. |
| `titleClass` | `string` | `'font-semibold'` | Classes for the visible title. |
| `description` | `string` | Omitted | Accessible description, visually hidden. |
| `closeLabel` | `string` | `'Close'` | Accessible label and tooltip for the close control. |
| `headerBackground`, `bodyBackground` | `string` | Omitted | CSS background values. Omission uses the theme. |
| `borderWidth` | `number` | `1` | Border width in pixels. |
| `centered` | `boolean` | `false` | Center the unanchored popup until dragged. |
| `width` | `string` | `'520px'` | Initial CSS width, bounded by the viewport. A drag resize can replace it. |
| `maxHeight` | `number` | Omitted | Optional maximum in pixels, further constrained by viewport height. A drag resize of the height replaces it. |
| `minHeight` | `number` | Omitted | Optional minimum in pixels, further constrained by viewport height; larger than a resized height while set. Ignored in fullscreen. |
| `resizable` | `boolean` | `false` | Adds a bottom-right resize handle. A height set with it lifts `maxHeight`; the dragged height and width stay viewport-bounded live (`min(...px, calc(100dvh|vw - 1rem))`), so a window that shrinks cannot leave the open popup hanging off-screen. |
| `anchorEl` | `HTMLElement \| null` | `null` | Positions near the supplied element when there is no `point`. |
| `point` | `{ x: number; y: number; align?: 'left' \| 'center' \| 'right' } \| null` | `null` | Viewport coordinates. Aligns the popup's left edge to `x` by default. Takes precedence over `anchorEl`. |
| `placement` | `'right' \| 'above' \| 'below-end' \| 'left'` | `'right'` | Placement for an element anchor. `left` puts the popup's right edge 12px left of the anchor, tops aligned; when it cannot fit between the window edge and the anchor it shrinks (resize-handle floor) so the anchor stays visible. |
| `hideHeader` | `boolean` | `false` | Hides the header and its close button. |
| `thinHeader` | `boolean` | `false` | Shows a thin drag bar and close icon. Suppresses `headerActions`. |
| `compact` | `boolean` | `false` | Uses denser header and body spacing. |
| `preventHorizontalScroll` | `boolean` | `false` | Hides horizontal body overflow while retaining vertical scrolling. |
| `closeOnOutside` | `boolean` | `true` | Enables backdrop dismissal, including right-click. |
| `closeOnInsideContextMenu` | `boolean` | `true` | Right-click inside dismisses. Set to `false` to retain native context menus inside the dialog. |
| `onContextMenu` | `(event: MouseEvent) => void` | Omitted | Handles a right-click inside the dialog unless a child already handled it. Call `preventDefault()` to keep the dialog open and suppress the native menu. |
| `fullscreenable` | `boolean` | `false` | Shows a Fullscreen/Restore toggle next to Close (visible headers only). Fullscreen spans the viewport width, stops below the app status bar (height measured at runtime), and preserves dialog state. |
| `fullscreen` | `boolean` | `false` | Bindable with `bind:fullscreen`. Reset to `false` when the popup closes. |
| `fullscreenLabel`, `restoreLabel` | `string` | `'Fullscreen'` / `'Restore'` | Accessible labels and tooltips for the toggle. |
| `trapFocus` | `boolean` | `true` | Passthrough to the bits-ui Dialog focus trap. Set `false` when focus must reach caller content portaled outside the dialog (e.g. the CodeMirror find widget). |
| `bodyScrollY` | `boolean` | `true` | Vertical scrolling on the shared Scrollbar body. Set `false` when regions inside the body scroll themselves. |
| `preventBodyScroll` | `boolean` | `true` | Enables the Bits UI document scroll lock while the popup is open. |
| `bodyClass` | `string` | `''` | Extra classes on the body; also enables the `flex flex-auto flex-col` body layout, matching `resizable`. |
| `layer` | `number` | Omitted | Overrides the content stacking level and places the backdrop one level below it. |
| `onClose` | `(reason: CloseReason) => void` | Omitted | Called after a transition from open to closed. |
| `headerActions` | `Snippet` | Omitted | Parameterless named snippet shown in the normal or compact visible header. |
| `children` | `Snippet` | Omitted | Parameterless body snippet rendered inside the shared Scrollbar. |

`CloseReason` is `'programmatic' | 'outside' | 'escape' | 'close-button' | 'context-menu'`. A caller closes programmatically by assigning `false` to the bound `open` state.

## Caller hooks

- `data-popup-initial-focus="true"` selects the initial focus target. Without it, focus prefers a selected option, then the first option, then the first matching focusable element.
- `data-popup-select-initial-value="true"` selects the text of the input receiving initial focus. The shared Input exposes both focus hooks as `initialFocus` and `selectInitialValue` props.
- `data-popup-no-drag="true"` on a header control or an ancestor within the header preserves pointer activation instead of starting a drag.
- `data-popup-portal-root` on an element portaled outside the dialog (e.g. `document.body`) excludes it from outside-click, outside-right-click, and context-menu dismissal — use it for floating caller widgets like editor find bars.
- With `hideHeader`, any caller element inside the content marked `data-popup-drag-handle` becomes the drag handle (delegated from the content's capture phase); controls inside it should carry `data-popup-no-drag="true"`.
- Dragging from a `data-popup-no-drag` control inside the handle row is a real drag (popup moves) and its drop-click is suppressed; a plain click still activates the control. Text-entry elements keep native selection instead.
- Overlay and content carry `-webkit-app-region: no-drag` — WebView2's native drag-region hit-testing bleeds through DOM overlays, so a popup overlapping the tab bar's drag region would otherwise start an OS window drag (a maximized window restores = size jump).

## Instance exports (via `bind:this`)

- `toggleFullscreen()` flips the bindable `fullscreen` state; entering fullscreen measures `.status-bar-container` at runtime for the bottom inset (25px fallback).
- `isFullscreen()` reads the current state.
- `requestClose(reason?)` closes with an explicit `CloseReason` (default `'programmatic'`) — for callers that render their own close control with `hideHeader`.

The template manages `data-popup-drag-handle` and derives IDs including `${id}-overlay`, `${id}-header`, `${id}-title`, `${id}-close`, `${id}-description`, `${id}-body` and `${id}-resize` where those elements render. On dismissal it restores focus to the previously focused element if it remains connected and visible.
