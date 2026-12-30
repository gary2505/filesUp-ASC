# Tabs contract

Import `Tabs` from `$lib/ui/tpl/tabs.svelte`. See the [example](../examples/tabs-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Tab strip ID and prefix for derived controls and popups. |
| `tabs` | `TabItem[]` | Required | Caller-owned, ordered tabs. |
| `activeTabId` | `string` | Required | Caller-owned active tab ID. The active tab is kept in the visible strip when possible. |
| `onSelectTab` | `(id: string) => void` | Required | Called for tab click, Enter or Space on a focused tab, and selection from overflow. |
| `headerActions` | `HeaderAction[]` | `[]` | Extra controls at the start of the strip. |
| `trailingActions` | `HeaderAction[]` | `[]` | Extra controls at the end of the strip. |
| `showFullscreen`, `showClose` | `boolean` | `false`, `true` | Show the trailing fullscreen and active-tab close controls when applicable. |
| `showOverflowClose` | `boolean` | `false` | Adds a close button to each eligible tab in the overflow popup. It appears on row hover or keyboard focus and uses `onCloseTab`. |
| `activeTabBold` | `boolean` | `true` | Gives the active tab medium weight. |
| `closeTabTitle` | `string` | Localized close label | Overrides the per-tab close tooltip. |
| `onCloseTab` | `(id: string) => void` | Omitted | Enables closing eligible tabs. Caller updates the list and active ID. |
| `onDeleteTab` | `(id: string) => void` | Omitted | Handles Shift+Delete on a focused tab and Shift-click on an enabled per-tab close button. |
| `onNewChatInTab` | `(id: string) => void` | Omitted | Adds a leading new-chat button to each visible tab. |
| `newChatInTabButtonId` | `string` | `${id}-start-new-chat` | Prefix for new-chat button IDs, suffixed with the tab ID. |
| `addTabButtonId` | `string` | `${id}-add-tab` | Optional override for the add-tab button ID. |
| `addTabLabelKey` | `TextKey` | `'tabs.context.addTab'` | Translation key for the add-tab button label and tooltip. |
| `allowCloseLastTab` | `boolean` | `false` | Allows closing the final tab when the item and callback permit it. |
| `showAddTabButton` | `boolean` | `true` | Shows the strip add button when `onAddTab` is supplied. |
| `addTabIcon` | `Snippet` | Built-in plus | Parameterless replacement icon for the strip add button. |
| `onReorderTabs` | `(ids: string[]) => void` | Omitted | Enables dragging visible tabs with a pointer-following tab preview and reports the new order. |
| `onFullscreen`, `onAddTab` | `() => void` | Omitted | Caller actions for fullscreen and adding a tab. `onAddTab` also adds a context menu command. |
| `onRenameTab`, `onDuplicateTab` | `(id: string) => void` | Omitted | Add the corresponding default context menu commands. |
| `onTabContextMenu` | `(event: MouseEvent, id: string) => void` | Omitted | Replaces the built-in tab context menu. |

`TabItem` requires `id` and `label`. It accepts `labelColor`, an optional `title` tooltip for the strip and overflow, a parameterless `icon` snippet, `closable` (defaults to `true`), and `alwaysShowClose` to keep an eligible close button visible. Use `shortLabel` to shorten visible text in the strip and overflow while keeping the full `label` as the accessible name. `HeaderAction` requires `id`, `label` and `action: () => void`, with an optional parameterless `icon` snippet and `disabled` state. Action IDs must be unique across the two ends of the strip. Supply caller-localized labels.

The strip emits `data-tab-id` on visible tabs. Left and Right arrows, Home, and End move focus between visible tabs. No props are bindable. Render the active tab's content in the caller. Narrow strips move tabs into a Popup-based overflow list.
