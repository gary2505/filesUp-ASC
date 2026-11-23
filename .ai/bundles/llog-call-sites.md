# llog — call-site / occurrence list

Rules learned from `.ai/bundles/llog-rules.md`:
- Format: `<t_ms>|<component>|<event>|<path>|<note>`
- Frontend: `llog(component, event, context?, note?)`; Rust: `debug_bundle::log_event(...)`
- component = 3 chars `[A-Z]`; event = 4 chars `[A-Z]` (Rust validates)
- Temp logs: event prefix `T` + 3 uppercase; cleanup regex `llog\(.*,\s*'T[A-Z]{3}'`
- Monitor logs: prefix `M` + 3 uppercase, keep commented out
- Canonical output log: `.ai/bundles/llog.md` (truncated on restart)

## A. Source files (workspace, ripgrep skipped hidden `.ai/` and ignored dirs)

| File | Lines with `llog` |
|---|---|
| `comment-logs.mjs` | 31, 32, 33, 39 |
| `crash-reporting\adapters\tauri\native\debug_bundle.rs` | 406, 641, 642 |
| `svelte-check-out.txt` | 45, 76 |
| `tauri-dev-log.txt` | 35, 39 |
| `src-tauri\sqlite\sqlite-amalgamation-3460100\sqlite3.h` | 2063, 2184 |
| `src\routes\+layout.svelte` | 18, 19 |
| `src-tauri\sqlite\sqlite-amalgamation-3460100\sqlite3.c` | 2376, 2497, 20225, 20226, 22957, 22958, 88362, 88363, 88367, 88368, 88375, 88409, 180066, 180067, 180454, 180455, 181053, 181055, 183351, 183353, 183354 |
| `src\lib\system\bug\bug-reporter.ts` | 4 |
| `src\lib\db1hub\DB1Hub-AI-Prompt.md` | 140, 143 |
| `src\lib\P3\store\tree.order.ts` | 15 |
| `src\lib\db1hub\connection-hub\server-connection-modal.svelte` | 30 |
| `src\lib\db1hub\connection-hub\mysql-connection-modal.svelte` | 30 |
| `src\lib\components\virtual-list-host.svelte` | 5, 7, 293, 347, 351, 416, 454, 546 |
| `src\lib\db1hub\connection-hub\connection-hub.service.ts` | 14, 123 |
| `src\lib\system\operations\session-restore.ts` | 241, 247, 249, 258, 261, 303, 344, 345, 361, 362, 407, 498, 576, 630 |
| `src\lib\system\operations\session-manager.svelte` | 119, 129, 134, 138, 139, 143, 144, 158, 193, 207, 403, 404, 409, 412, 416, 419, 459, 464 |
| `src-tauri\src\testing\test_cases.rs` | 8, 12 |
| `src\lib\system\logging\llog.ts` | 3, 6, 8, 9, 19, 21, 47, 50, 56, 66 |
| `src\lib\db1hub\workspace\WorkspaceSpPanel.svelte` | 27, 896, 897, 1034, 1035, 1051, 1901, 2217, 2243, 2249, 2263, 2278, 2279, 2280, 2281, 2288, 2314, 2316, 2325, 2334, 2344, 2385, 2391 |
| `src\lib\testing\autotest-runner.svelte` | 8 |
| `src\lib\db1hub\workspace\WorkspaceDataPanel.svelte` | 21 |
| `src\lib\components\Icon-for-file.svelte` | 51, 52, 61, 62 |
| `src\lib\stores\panelVisibility.store.ts` | 15 |
| `src-tauri\src\lib.rs` | 69, 145, 277 |
| `src\lib\app\App.svelte` | 445 |
| `src-tauri\src\debug\mod.rs` | 5, 7, 12, 16, 19, 22, 25, 28, 30, 33, 36, 60, 86, 92 |
| `src-tauri\src\debug\llog_file.rs` | 1, 14, 39, 54, 65, 75, 77, 85, 94, 130, 146, 152, 172, 176 |
| `src-tauri\src\mssql_backend.rs` | 267, 545 |
| `src\lib\db1hub\system\logger.ts` | 8 |
| `src\lib\folderTree\properties\properties-dialog.svelte` | 40 |
| `src\lib\app\main.ts` | 201 |
| `src\lib\db1hub\schema\SchemaInspector.svelte` | 16 |
| `src\lib\features\compare\compare-adapter.ts` | 8 |
| `src\lib\features\compare\compare-client.ts` | 42 |
| `src\lib\features\compare\compare-mode-controller.svelte.ts` | 15, 212 |
| `src\lib\features\compare\compare-session.svelte.ts` | 11, 15 |
| `src\lib\folderTree\parts\IconSelect.svelte` | 6 |
| `src\lib\folderTree\contextMenu\ContextMenu.svelte` | 132, 349, 419 |
| `src\lib\P3\Preview\stores\p3.store.ts` | 32 |
| `src\lib\P3\FolderTreePanel.svelte` | 50, 1429, 1435, 1497, 1736, 2523, 2807, 2820, 2826 |
| `src\lib\P3\Preview\resize.svelte` | 12 |
| `src\lib\features\compare\p23-actions-panel.svelte` | 42, 54, 55 |
| `src\lib\P1\PinnedFoldersSection.svelte` | 27, 29 |
| `src\lib\folderTree\controls\NewItemControl.svelte` | 4, 48, 51, 54 |
| `src\lib\features\compare\compare-store.svelte.ts` | 10 |
| `src\lib\features\toast\toast-center-store.ts` | 3 |
| `src\lib\features\theme\theme-switcher.svelte` | 4 |
| `src\lib\features\languages\i18n.ts` | 5, 230, 234, 236, 363, 367, 371, 373, 376 |
| `src\lib\P3\controls\NewViewControl.svelte` | 9, 520 |
| `src\lib\P3\parts\deleteDialogs.ts` | 10 |
| `src\lib\P3\P3Panel.svelte` | 27, 133 |
| `src\lib\P3\parts\DetailsView.svelte` | 5 |
| `src\lib\P3\Preview\P3-preview.svelte` | 57, 731, 845, 2114, 2142, 2264, 2270, 2283, 2346 |
| `src\lib\P3\parts\folderTreePanelClipboard.ts` | 53, 1272, 1342 |
| `src\lib\features\statusbar\status-bar.svelte.bak` | 21 |
| `src\lib\features\statusbar\status-bar.svelte` | 21 |
| `src\lib\layout\tabs\Tab1Layout.svelte` | 34, 436, 437, 446, 518, 519, 522, 527, 530 |
| `src\lib\features\pdf-workspace\pdf-workspace.svelte` | 57, 1045, 1053, 1082, 4397 |
| `src\lib\office-v1-2\office-typing-trace.ts` | 1, 12 |
| `src\lib\P2\controls\NewViewControl.svelte` | 8, 238, 307, 389, 447 |
| `src\lib\P2\utils\registry.ts` | 9 |
| `src\lib\P3\Preview\drawing\color-mini-palette.svelte` | 15 |
| `src\lib\features\sidepanel\side-panel.svelte` | 31, 45, 161, 179, 279 |
| `src\lib\features\sidepanel\side-panel-store.ts` | 26, 119, 147, 149, 152 |
| `src\lib\P3\Preview\drawing\drawing-controller.svelte.ts` | 84, 7973, 7981, 11100, 11558, 11944, 11979, 12013 |
| `src\lib\P3\Preview\drawing\drawing-canvas.svelte` | 44 |
| `src\lib\features\pdf-workspace\components\pdf-canvas.svelte` | 23, 157, 158, 375, 376, 377, 683, 816 |
| `src\lib\P3\parts\TreeRowDets.svelte` | 50 |
| `src\lib\features\settings\settings-store.ts` | 32, 96, 107, 211, 214, 216 |
| `src\lib\P3\parts\PasteSnackbar.svelte` | 14 |
| `src\lib\P2\parts\deleteDialogs.ts` | 10 |
| `src\lib\P3\parts\operationLock.ts` | 6 |
| `src\lib\P2\store\view.store.ts` | 94, 99, 104 |
| `src\lib\P2\store\tree.store.ts` | 109, 120, 330, 446, 456, 460, 472, 493, 507, 536, 542, 571, 576, 619, 628, 947, 952, 965, 971, 1025, 1036, 1446 |
| `src\lib\P2\store\tree.order.ts` | 13, 86, 131, 180, 184 |
| `src\lib\services\fsWatcher.ts` | 9, 13, 132 |
| `src\lib\features\settings\settings.ts` | 22, 515, 520, 524, 542, 554, 558, 600 |
| `src\lib\P2\FolderTreePanel.svelte` | 183, 390, 400, 409, 423, 778, 785, 792, 796, 815, 854, 871, 875, 884, 900, 920, 922, 1163, 1361, 1438, 1450, 1465, 1472, 1481, 1489, 1947, 2042, 2952, 3200, 3331, 3332, 3344, 3575, 3585, 3771, 3841, 3844, 3959, 3971, 3972, 4095 |
| `src\lib\P2\parts\folderTreePanelClipboard.ts` | 13, 18, 20 |
| `src\lib\P2\folderTree\thumbnail\thumbnail.service.ts` | 260, 261 |
| `src\lib\P3\Preview\drawing\drawing-shortcuts.ts` | 16, 30 |
| `src\lib\P2\parts\DetailsView.svelte` | 5 |
| `src\lib\features\pdf-js-v2\services\pdf-annotation-controller.svelte.ts` | 16, 105, 108 |
| `src\lib\P2\parts\operationLock.ts` | 6 |
| `src\lib\P2\parts\TreeRowDets.svelte` | 39, 240 |
| `src\lib\features\pdf-js-v2\components\pdf-preset-row.svelte` | 16, 85, 97 |
| `src\lib\features\pdf-js-v2\components\pdf-preset-context-menu.svelte` | 14, 62 |
| `src\lib\features\pdf-js-v2\components\pdf-preset-tile.svelte` | 14, 45 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-annotation-overlay.svelte` | 19, 49, 81, 84, 89 |
| `src\lib\features\pdf-js-v2\services\pdf-shortcuts.ts` | 28, 50, 257, 271, 304, 310, 314, 327 |
| `src\lib\features\pdf-js-v2\services\pdf-v2-loader.ts` | 10, 22, 36, 49 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-canvas.svelte` | 12, 79, 95, 103, 107, 146, 149, 174, 187, 197 |
| `src\lib\P3\Preview\drawing\favorites.ts` | 2 |
| `src\lib\features\panels\p23-actions-panel.svelte` | 40, 52, 53 |
| `src\lib\features\pdf-js-v2\presets\pdf-preset-storage.ts` | 7, 14, 85, 89, 96, 101, 107, 124, 161 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-dock-zone.svelte` | 9, 39, 40, 48 |
| `src\lib\features\pdf-js-v2\presets\pdf-preset-store.svelte.ts` | 14, 54, 57, 142, 167, 191, 247, 267, 307, 321, 392 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-pager.svelte` | 8, 51 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-properties-modal.svelte` | 9, 165, 168 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-save-button.svelte` | 15, 213, 218, 236, 242, 249, 255, 291, 409, 412, 441, 451, 461, 471, 549, 554 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-split-modal.svelte` | 16, 116, 159, 164 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-thumbnails.svelte` | 14, 68, 71, 96, 101, 104, 147, 152, 157, 168, 182, 190, 213, 216, 218, 272, 279, 281, 297, 310, 334, 383, 393, 395, 401, 486, 519, 532, 533, 719, 720, 722, 724 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-tools-panel.svelte` | 19, 224, 267, 273, 279, 616, 629, 641, 674, 691, 707 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-viewer.svelte` | 16, 111, 148, 171, 216, 228, 284, 297, 302, 318, 331, 342, 369, 376, 403, 422 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-workspace.svelte` | 17, 55, 59, 63, 171, 173, 210, 238, 250, 254, 295, 301, 309, 318, 341, 343, 347, 356, 361, 370, 390, 392, 396, 423, 458, 462, 483, 487, 494, 498, 511, 513, 644 |
| `src\lib\features\pdf-js-v2\components\pdf-v2-zoom.svelte` | 8, 77 |
| `src\lib\P3\Preview\drawing\style-popup.svelte` | 34 |
| `src\lib\P3\Preview\drawing\toolbar\toolbar-tab-draw.svelte` | 387 |
| `src\lib\P3\Preview\drawing\toolbar\toolbar-colors.svelte` | 16 |

## B. Hidden `.ai/` docs, prompts, test history

| File | Lines with `llog` |
|---|---|
| `.ai\bundles\!Snipped-promps.txt` | 5, 24, 26, 29, 30, 36, 145, 153, 190, 192, 224, 227 |
| `.ai\dev-monitoring.md` | 14, 32, 74, 109, 120, 162, 190, 191, 194, 197, 272, 279 |
| `.ai\AgentPrompt\!AI-Agent-Session-Prompt.md` | 11 |
| `.ai\bundles\Agent-llog-format-guide.md` | 1, 29, 45, 46, 53, 63, 74, 77, 84, 111, 112, 116, 123, 127, 132, 133, 139, 141, 152, 156, 161, 162, 168, 170, 174, 176, 182, 187, 191, 206, 207, 208, 209, 217, 218, 222 |
| `.ai\bundles\AGENT-PROMPT.md` | 17, 70, 71, 77 |
| `.ai\AgentPrompt\!New-Plan-Ideas.md` | 11, 18, 325 |
| `.ai\AgentPrompt\!Snipped-promps.txt` | 5, 24, 26, 29, 30, 36, 145, 153, 190, 192, 224, 227 |
| `.ai\bundles\llog-rules.md` | 4, 5, 6, 11, 12, 13 |
| `.ai\test-history\001-delete-direct-permanent.toml` | 9 |
| `.ai\test-history\003-delete-staging.toml` | 9 |
| `.ai\AgentPrompt\Agent-llog-format-guide.md` | 1, 29, 45, 46, 53, 63, 74, 77, 84, 111, 112, 116, 132, 133, 134, 135, 143, 144, 148 |
| `.ai\test-history\005-delete-undo-staging.toml` | 9 |
| `.ai\test-history\007-delete-disk-space.toml` | 9 |
| `.ai\AgentPrompt\AGENT-PROMPT.md` | 17, 69, 70, 76 |
| `.ai\AgentPrompt\AGENT-Snackbar-Popup.md` | 641 |
| `.ai\test-history\009-delete-idempotent.toml` | 9 |
| `.ai\test-history\011-delete-crossplatform.toml` | 9 |
| `.ai\test-history\013-delete-staging-cleanup.toml` | 9 |
| `.ai\AgentPrompt\AI-Templat-Current-stage-06-08.md` | 31, 160, 161, 167 |
| `.ai\test-history\015-delete-folder-size.toml` | 9 |
| `.ai\AgentPrompt\AI-Test-System-Rules.md` | 29, 30, 41, 80, 139, 172, 184, 198 |
| `.ai\AgentPrompt\AI-test-workflow.md` | 32, 112, 121, 176, 196, 216, 236, 270, 309, 335, 371, 384 |
| `.ai\test-history\TEST-SUITE-SUMMARY.md` | 109, 133, 155 |
