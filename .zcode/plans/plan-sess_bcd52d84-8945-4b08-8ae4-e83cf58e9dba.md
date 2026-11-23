# P1 "Recent" icon — Implementation Plan

## Context

The Recent view (p2Mode `RECENT`) is currently reachable only from the SideBar 🕒 item. The user wants a Recent icon in the **P1 file-tree panel** (MyPCPanel — the left panel with Pinned / This PC sections), placed **after the This PC section** as a standalone header row.

## Changes (2 files)

**1. `src/lib/P1/MyPCPanel.svelte`** — add a "🕒 Recent" header row after the This PC section block (~line 2842), styled like the existing section headers (`.pinned-header` container + `.section-title` button; reuse the `.thispc-title` clickable-title styles already defined in its scoped CSS):
- Single click → `navigateToP2('Recent', { source: 'recent-header' })` — the existing P1→P2 prop-callback function at `MyPCPanel.svelte:410-425` (same route "This PC" uses; MyPCPanel stays free of p2Mode imports)
- `title`/`aria-label` on the button; hardcoded English label "Recent" matching the "Pinned"/"This PC" section titles (P1 strings are not i18n'd)
- Note: MyPCPanel already uses runes syntax (`$props`/`$state`, `onclick=`) — the addition matches that file's existing style

**2. `src/lib/layout/tabs/Tab1Layout.svelte`** — in `handleFolderSelected` (~line 575), add a sentinel branch next to the `'This PC'` one:
```ts
if (path === 'Recent') { p2ModeActions.setRecentMode(); return; }
```
This keeps all p2Mode switching centralized in Tab1Layout (where 'This PC', RECENT-restore, and close handlers already live), and works from both explorer and Services tabs since both mount MyPCPanel with the same callback/window-event path.

## Reuse
- `navigateToP2` (MyPCPanel:410) — existing P1→P2 funnel, no new wiring
- `p2ModeActions.setRecentMode()` (p2Mode.store.ts) — added in the previous task
- `.pinned-header` / `.section-title` / `.thispc-title` — existing scoped CSS classes

## Verification (no pnpm checks per rule)
User runs app: P1 shows "🕒 Recent" under This PC → click → explorer tab P2 swaps to the Recent view; ✕ returns to previous folder; existing Pinned/This PC behavior unchanged.