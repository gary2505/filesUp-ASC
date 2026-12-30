# FilesUP version-block migration checklist

Planning only. Checked items record source review, not runtime verification. All Core and package classifications remain provisional.

## Phase 1 — Learn the architecture

- [x] Review fractalApp `.ai/version-block-architecture.md`, relevant sections of `.ai/architecture.md` and `plan/refactor-svelte-rename.md`.
- [x] Trace versioned entries and review Global Search package artifacts, loader, compatibility checks and recovery.
- [x] Inventory registered tools in `src/ai-tools` and identify Code Map and P4 reuse candidates.
- [x] Record FilesUP requirements below.
- [ ] Verify activation, failed updates and rollback in a running test app during implementation.

### Findings from D:/fractalApp

- Trace imports from `src/App.svelte` and verify the selected version at runtime. The main-v1-4 composer imports p4-v1-0, a wrapper for p4-v1-1. A versioned source folder alone does not establish package support.
- Keep one active folder per block and retain older revisions in Git. Preserve standalone panel and composer rollback entries. Use lowercase kebab-case names with -v1-0 style suffixes, stable registered IDs, public exports, manifest, README and focused tests. Preserve saved protocol and data IDs. Bump minor for compatible additions and major for breaking changes.
- `src-tauri/target/global-search-packages` contains JS and JSON pairs for 1.1.13 and 1.1.14. JSON carries script and CSS. The component expects host services and exports component, version and hostApi. Artifact presence does not establish the installed version.
- Review references for implementation — `scripts/build-global-search-package.mjs`, `src/global-search/global-search-v1/search-package-{host-api,loader,entry}.ts`, `src-tauri/src/global-search/update.rs` and `scripts/global-search-update-test.mjs`. Rust specifies bundled 1.1.13, schema 3, host API 1 and a block-specific ID. It verifies signed releases and bundle contents, separates installation from activation, persists active-version.json and supports recovery to bundled code. Replace local test feed and test trust settings before production.
- Keep native access, policy enforcement, verification and rollback in stable Core. Package only behavior supported by the installed host API. New Rust capabilities require an application release.

## Phase 2 — Project analysis tools

Started with existing tools only. No application or tool source changes.

- [x] Check standalone availability. fractalApp's folder_tree_maintain runs through CoreBridge and Rust in src-tauri/src/ids_registry.rs. Code Map uses the desktop workspace and TauriDB. scripts/codemap-desktop-replay.mjs creates a temporary fixture. Neither native tool was copied or run.
- [x] Export .ai/idx/filesup-tree.json as a sorted array of 1,803 relative file paths. A second enumeration matched exactly. This excludes hidden and ignored paths and empty folders. It is separate from the native folder-tree.json format.
- [x] Run `node tools/idx/index.mjs` to refresh .ai/idx/project-idx.json, ui-idx.json and i18n-idx.json. Verified JSON parsing and all 1,448 scanned source paths on disk. Use the 2,733 symbols, 3,293 imports and 3,339 UI entries for navigation. These indexes do not provide Code Map ranking or verified source packets.
- [x] Manually inspected src/lib/P3/Preview/text-save-copy.svelte. Its direct save call is recorded below. The parse warning remains unresolved.
- [ ] Evaluate native tool adaptation when coding is in scope. Keep the existing FilesUP indexer for overlapping functionality.

Refresh the path inventory from the FilesUP root with PowerShell using the existing command-line tools.

```powershell
rg --files --path-separator / -g '!**/{target,node_modules,build,dist,coverage,vendor,rust-analyzer,tmp}/**' -g '!**/secrets*' -g '!**/credentials*' | Sort-Object -CaseSensitive | ConvertTo-Json | Set-Content -Encoding utf8NoBOM .ai/idx/filesup-tree.json
```

- [ ] Compare FilesUP equivalents with `src/ai-tools/ai-tools-v1-0/registry.ts`. Record reuse, adaptation or exclusion for each of the 13 tools.
  - [ ] Read and discovery — list_files, read_file, search_text, search_idx, search_codemap.
  - [ ] Maintenance — check_ids_freshness, refresh_ids, folder_tree_rebuild, folder_tree_update.
  - [ ] Controlled mutations — write_file, create_file, create_folder, refactor_path. Keep these outside the read-only audit.
- [ ] Assess `src/ai-tools/code-map/code-map-v1-1`, project and UI index workers, ID extraction, folder-tree maintenance, permissions, native dependencies and tests. Share one implementation between analysis and P4 wherever possible.
- [ ] Start with the existing .ai/idx/folder-tree.json format. Generate additional views only where existing indexes lack coverage.

| Proposed cache | Purpose |
| --- | --- |
| project-tree.json or folder-tree.json | Directories and files |
| dependencies.json | Imports and dependency edges |
| exports.json | Public interfaces |
| rust-commands.json | Native handlers and registrations |
| ui-components.json | Panels, components and templates |
| feature-map.json | Feature ownership |
| block-candidates.json | Potential packages |
| core-map.json | Installation-dependent code |

- [ ] Exclude dependencies, generated files and build outputs. Track hashes, deletions and renames. Compare incremental refresh with a clean rebuild.
- [ ] Validate cache accuracy against disk and use targeted lookups for subsequent analysis.

## Phase 3 — FilesUP architecture audit

- [x] Audit cached frontend and native inventory, versioned folders and build-time wiring.
- [x] Trace startup and representative native calls. Record gaps in the required policy boundary.
- [x] Identify shared state, registries, events and cross-feature dependencies affecting extraction.
- [ ] Before extraction, verify runtime entry selection, permissions and rollback in a packaged build. Complete the command-by-command and event-consumer inventory.

### Phase 3 findings — static audit

All 1,448 project-index source hashes matched disk. The path inventory contains 1,803 entries. Counts below are cached import records, including possible type-only and inactive imports. Relative paths are excluded from the dependency counts. Directory-level dependencies alone do not prove runtime module cycles.

**Current release boundary.** No independently installable FilesUP feature was verified. AppLayout uses static imports and build-resolved dynamic imports. Locale JSON is bundled via Vite in features/languages/i18n.ts. No feature package verifier, active-version selector or rollback loader was found in the audited paths. static/gs-manifest.json contains directory entries. The version suffixes below identify source revisions only. Plan on an application build for current changes.

**Startup.** src-tauri/src/main.rs calls app_lib::run in lib.rs, which manages native state and registers commands. src/routes/+layout.svelte loads app/main, styles, translations and UI scale. +page.svelte mounts src/lib/app/App.svelte, which initializes settings, startup and watchers and renders layout/AppLayout.svelte. AppLayout owns navigation context, P0 keyboard handling, resizing and branch selection. layout/tabs/Tab1Layout.svelte composes file panels. DB Hub, System, P4, preview and search have separate lazy imports.

**Native boundary.** Under src/lib, global-search-v1/services/search.service.ts and compare-v1/service.ts call tauri/invoke-op.ts. It wraps invoke in request.run using operation policies, cancellation and opId. system/async/policies.ts governs timeout and retry. This does not establish package authorization. The index contains 33 @tauri-apps/api/core import records, including inactive code. Review each before exposing a block. P3/Preview/text-save-copy.svelte line 207 calls save_file_base64 directly, registered in Rust lib.rs. Route writes through a host capability with explicit authorization and no automatic retries before extraction.

**Shared dependencies.** P2 imports folderTree 31 times and folderTree imports P2 13 times. P3 imports folderTree 25 times and P2 five times. P3 and Office reference each other 10 and 11 times respectively. Office imports Search eight times and Search imports P3 eleven times. Compare and Office also reference each other. Separate navigation, selection, editor buffers, dirty state, drafts and save confirmation contracts before independent releases. Preserve SYSTEM_NAVIGATION_HISTORY, p0Panels, settings/registry.ts and P2/P3 utils/registry.ts identities. Inventory keyboard listeners and cleanup on block unload.

### Proposed installation-only Core

| Ownership | Evidence and reason |
| --- | --- |
| Tauri executable, startup, command registration, native state | src-tauri/src/main.rs and lib.rs compile native handlers into the installed app. |
| Native file operations, scans, transfers, watchers, cancellation, settings, platform integration | Rust owns filesystem access, process state and OS resources. Expose scoped operations to UI blocks. |
| DB pools, keyring, discovery, Office adapter, comparison and conversion engines | Native dependencies require a new binary. lib.rs includes src/lib/file-converter/converter-v1-0/backend.rs by path despite its frontend location. |
| Minimal shell and recovery, shared runtime, bridge and policy enforcement | Keep boot, fallback rendering, host API negotiation and capability checks available when a feature fails. Extract feature-specific AppLayout logic later. |
| Future package manager | Add trusted verification, compatibility checks, atomic selection, health checks and rollback to Core before independent delivery. |

### Package candidates after Core support

Paths are relative to src/lib unless specified. Each candidate requires a stable host API, declared permissions, compatibility tests and a bundled fallback. Native changes remain installation-only.

| Candidate | Proposed boundary and extraction prerequisite |
| --- | --- |
| Home page — home-page/homepage-v1-0 | Suggested first UI pilot. Supply actions, history, platform flags and conversion presets from host. Keep document handling in Office. |
| Languages and themes | Start with validated data packs. Add runtime asset loading, key checks and bundled defaults. |
| Global Search — global-search-v1 | Separate query UI and result navigation from P3 preview, workspace selection and native searches. Reuse the fractalApp package design. |
| Compare — compare-v1 | Package diff UI and session logic after defining buffer, save and close contracts. Keep compare_v1 commands native. |
| Converter — file-converter/converter-v1-0 | Package format controls and progress UI against installed backend capabilities. |
| P0, P1 and shell controls | Split features/sidepanel, P1, tabs, navbars, toolsbar and statusbar around host navigation, layout, shortcuts and selection. |
| P2 and folderTree | Migrate together initially. Isolate scan, watch, context menu and file mutation services. |
| P3 and features/pdf-js-v2 | Separate viewer and editor contributions behind preview, dirty-buffer, save and disposal contracts. |
| Office — office-v1-2 | Package document UI and drafts against versioned Office commands. Check saved formats and unsaved work on downgrade. |
| DB Hub — db1hub | Separate connection UI and query tabs from credentials, pools and shared connection state. |
| P4 AI — db1hub/panels/P4-AIPanel.svelte | Adapt fractalApp P4 per Phase 5. Preserve open/onToggle/width, chat store, driver prompts and activeConnection in both hosts. |
| System and settings | Separate src/system-v1-0, startup-app-v1-0 views and settings forms from privileged native actions, schema validation and persistence. |

Keep common UI templates, translations API, path helpers, logging and shared stores host-provided initially. Avoid duplicate runtime instances. No new block IDs assigned.

## Phase 4 — Define permanent Core

- [x] Define the minimum permanent Core, app-release inputs and ownership.
- [x] Specify the proposed host API, compatibility, installation, activation and recovery rules.
- [ ] Verify the release build dependency list per target and feature flag when builds are in scope. Exercise the contracts with a pilot package before freezing API v1.

### Permanent Core decision

Core must start with every optional package disabled. It owns the executable and windows, boot and recovery UI, stable ID resolution, shared runtime identity, permission enforcement, native dispatch, package trust and selection, and durable host state. Keep a bundled fallback for essential navigation and recovery. Core must be able to disable a failing package and restore a working selection without loading that package.

Native feature engines remain **app-release dependencies** while linked into Rust. Their domain logic belongs to the feature team. Keep panel markup, editor workflows, search ranking, AI prompts, document presentation, DB screens and feature preferences out of the permanent host contract.

### Whole-app update inventory

Paths are relative to the FilesUP root. Braces enumerate alternatives. Folder entries cover production modules reached by the indicated entry, including transitive imports. Only changes affecting the shipped artifact require release. Test fixtures, unused files, generated outputs and developer-only changes are excluded.

| Installed owner | Exact source paths or entry roots | Release reason |
| --- | --- | --- |
| Binary and installer | src-tauri/{Cargo.toml,Cargo.lock,build.rs,tauri.conf.json}, src-tauri/src/{main.rs,lib.rs} | Cargo dependencies, build context, windows, native state and command registration. |
| Window permissions and assets | src-tauri/capabilities/{default.json,default copy.json,document-events.json}, src-tauri/icons/{32x32.png,128x128.png,128x128@2x.png,icon.icns,filesUp.ico} | Review both main-window capability files, including the copy with its own identifier. Confirm effective grants in a release build. Icons are installer inputs. |
| Files, operations and diagnostics | Under src-tauri/src/ — commands/, debug/, ops/, registry/, transfer/, {cancel,exlog,folder_scan,gps_backend,metrics,model,open,ops_multi_os,pinned,util}.rs and crash-reporting/adapters/tauri/native/ at repository root | Compiled handlers, cancellation, OS access and panic reporting. |
| Settings and embedded defaults | src-tauri/src/{settings,settings_manager,ui_scale}.rs, src-tauri/templates/pinned_{windows,macos,linux}.json, src/lib/features/settings/ui-scale-values.json | Rust embeds these JSON defaults. User settings values remain runtime data. |
| Database | src-tauri/src/{db1hub,db1hub_sp_test,db1hub_pool,db1hub_keyring,db_discovery,mssql_backend,mssql_discovery,mssql_diagnose}.rs, src-tauri/sqlite/{Cargo.toml,src/} | Linked providers, connection lifetime and credential access. |
| Office | src-tauri/src/office-v1-2/{office-adapter,session-store,cleanup}.rs, office-v1-2/{Cargo.toml,src/,vendor/casual-doc-odf/,licenses/}, src/lib/office-v1-2/font-defaults.json | Local Cargo crates, bundled licenses and compiled font defaults. The Svelte Office UI can later move separately. |
| Compare and conversion | src-tauri/src/{compare/,compare_v1/}, src/lib/file-converter/converter-v1-0/backend.rs | Linked Rust modules even where the path sits inside a UI folder. |
| System and startup | src-tauri/src/startup-app/ and the src/system-v1-0/ files below | Direct Rust path imports from lib.rs and startup-app/mod.rs. |

System files under src/system-v1-0/ requiring app releases when compiled behavior changes

- startup-approval.rs, packaged-startup-state.rs, startup-machine-change.rs
- disk-cleanup.rs, cleanup-files.rs, browser-profiles.rs, browser-privacy.rs
- windows-scan.rs, windows-packages.rs, app-inventory.rs, winget-apps.rs, installed-apps.rs
- duplicate-files.rs, recycle-copy.rs, volume-reader.rs, disk-usage.rs, change-snapshots.rs, recent-changes.rs

### Frontend release boundary

Today src-tauri/tauri.conf.json packages ../build. All reachable frontend changes, including lazy chunks and shipped static assets, require an app release until a loader exists. The host build depends on package.json, pnpm-lock.yaml, svelte.config.js, vite.config.ts, postcss.config.js and tailwind.config.ts. Changes to tooling alone do not force a user update.

| Existing paths | Keep installed after extraction | Move behind contracts |
| --- | --- | --- |
| src/app.html, src/routes/{+layout.ts,+layout.svelte,+page.svelte}, src/lib/app/{main.ts,App.svelte,startupOrchestrator.ts,app.css} | Import-independent recovery, boot order, shared runtime, base styles and locale fallback | Panel initialization, watcher preferences and feature-specific startup tasks |
| src/lib/system/bug/{recovery-state,diagnostic-policy,bug-reporter}.ts, src/lib/system/logging/ | Minimal-mode state, fatal handling, redaction and logging service | Optional diagnostics views |
| src/lib/layout/AppLayout.svelte, src/lib/layout/tabs/{Tab1Layout,DbHubLayout}.svelte | Window and slot lifecycle, focus routing, close coordination and fallback | Individual panels, feature imports and tab-specific composition |
| src/lib/tauri/{invoke-op,ipc,window,safe-close-window}.ts, src/lib/system/async/, src/lib/shared/tauriReady.ts | Host transport, readiness, request IDs, cancellation, operation policies and window lifecycle | Typed feature clients calling granted host operations |
| src/lib/settings/registry.ts, src/lib/{P2,P3}/utils/registry.ts, src/lib/features/languages/i18n.ts, src/lib/ui/tpl/ | Stable registration rules, locale service and shared runtime adapters | Feature registrations, translations and views. Existing registries retain their own IDs. |

The package manager, host API registry and package authorization layer are proposed responsibilities. No existing implementation path or new canonical ID is assumed.

### Proposed Core API v1

These are contract descriptions for Phase 6. They do not register commands or IDs. The host binds each call to the verified active block, version, window, workspace and granted permissions. A block cannot supply its own authority.

| Host service | Input → result | Contract and ownership |
| --- | --- | --- |
| Discovery and lifecycle | Manifest ID, version, host API range, dependencies, requested capabilities → compatibility result and scoped context | Core resolves existing IDs, rejects duplicates and unmet requirements, mounts one version, waits for readiness and disposes listeners and tasks on unload. |
| Shell and navigation | Registered slot, tab or selection reference and intent → accepted action or refusal | Host owns focus, navigation history, resize state and shortcuts. Blocks report dirty state and may defer close for a save decision. |
| Files and operations | Granted resource reference, typed operation, validated arguments and cancellation token → operation ID, progress and typed result | UI → CoreBridge → Policy Engine → Rust. Enforce scope in native code. No raw invoke or generic command passthrough. No automatic replay of writes. |
| Feature backends | Service version, opaque session handle and typed request → result or unsupported capability | Separate optional services for search, compare, Office, conversion, DB, system tools and future P4 providers. Keep credentials, pools and OS handles native. |
| Settings and persistence | Block namespace, schema version, expected revision and validated value → snapshot or conflict | Host isolates storage, retains prior readable state during upgrades and rejects incompatible rollback. Blocks own their schema and migrations. |
| Events and shared UI | Registered event or UI contribution, schema and scoped subscription → disposer | Host provides locale, theme, shared template adapters and typed selection or document events. No cross-block imports of mutable stores. |
| Diagnostics | Operation ID, severity, bounded redacted detail → trace reference | Host owns redaction and crash recovery. Return stable errors for denied, unsupported, invalid, cancelled, timed out, conflict and unavailable operations. |
| Updates and recovery | Trusted management action and verified release reference → staged, active, failed or restored selection | Restricted to Core management UI. Blocks can read their own status and report health. They cannot grant permissions, install peers or select versions. |

### Release and recovery rules

- [ ] Before loading executable packages, review the current null CSP, broad asset protocol scope and both main-window capability definitions. Request timeouts and retries do not authorize operations. Enforce separation from raw Tauri APIs before permitting package code.
- [ ] Verify signature, payload digest, registered ID, platform, host API range, dependency versions and grants before staging. Refuse incompatible packages without changing the working selection. Require an app release for new native operations, expanded host authority or unsupported runtime changes.
- [ ] Default to activation on restart. Resolve dirty documents first, retain the previous verified package and compatible state, then switch selection atomically. Commit after readiness and health checks. On failure restore the previous version or bundled fallback. Safe mode must skip optional packages.
- [ ] Allow package-only releases for compatible UI, data and feature logic using existing grants and APIs. Keep older API contracts available while supported packages depend on them. Verify upgrade, downgrade, interrupted installation and denied access with the pilot.

## Phase 5 — Define independently updatable blocks

- [x] Map proposed package ownership, dependencies, Core services, extraction complexity and priority across the cached project.
- [x] Classify shell, panels, tools, viewers, Office, DB, AI, data packs and shared infrastructure.
- [ ] Validate each boundary against production imports, native grants and saved state before creating its manifest. Verify independent upgrade and rollback before marking any block independently installable.

### Phase 5 inventory and reading guide

**Currently verified independent packages — zero.** The tables describe target release units. Existing version suffixes and lazy imports do not supply an installer. The Phase 4 loader, authorization, bundled fallback and recovery checks precede every wave. P4 AI is a required migration. Its host contracts should be designed early even though activation comes later.

Scope uses the 1,295 paths under src/ in .ai/idx/filesup-tree.json, project-idx.json imports and targeted source checks. Paths below are relative to src/lib/ unless prefixed by ~/ for the repository root. A trailing slash owns the complete subtree. Braces expand alternatives. More specific rows take precedence over parent folders. Phase 4 native files, embedded JSON and host responsibilities always take precedence. Tests and documentation follow their owner for maintenance only. Retain unreferenced or experimental variants outside the shipped entry graph.

Dependencies are the integration points to remove or adapt, including shared state. They are not a list of mandatory co-installed packages. Use host contracts and optional contributions so a missing peer disables only its dependent action. All executable packages need discovery, lifecycle, scoped UI/events, redacted diagnostics and recovery. The API column lists additional Phase 4 operations. Use signed, versioned UI packages unless marked data. Activate on restart initially.

Complexity estimates reflect extraction risk. Low means isolated data or presentation. Medium needs a small host adapter. High spans shared state or native operations. Very high involves multiple owners, privileged actions, live sessions or durable edits. Wave numbers set migration priority. Within a wave, start at the top and satisfy dependencies before activation.

### Wave 1 — Prove package delivery

| Block | Source ownership | Dependencies to isolate | Required Core API | Complexity |
| --- | --- | --- | --- | --- |
| Language packs, data | features/languages/{ar,en,es,fr,ja,ru,zh,_meta}.json | i18n.ts, locale selection and bundled English fallback | Validate keys and placeholders, resolve locale, revert invalid catalog | Low |
| Home, first executable pilot | home-page/homepage-v1-0/ including home-page.svelte and document-picker.svelte | P0 actions, System history arrows, conversion presets, platform store | History snapshot, route intent, picker and supported formats | Medium |
| DB reference packs, data | ~/static/{help-mssql.v1.json,help-sqlite.v1.json,reserved-keywords/} | DB dialect selection and query editor | Schema-checked assets by dialect, default fallback | Low |
| AI driver prompts, data | ~/static/{ai-prompts.json,ai-prompts/} | DB prompt-sync.service.ts and driver selection | Validate version and driver, cache and restore prior content. No authority changes | Medium |
| Appearance and language controls | features/theme/theme-switcher.svelte, features/languages/{change-language,language-switcher}.svelte | Theme settings, locale service and status bar | Read and set supported theme or locale, subscribe to changes | Low |

### Wave 2 — Extract bounded views and tools

| Block | Source ownership | Dependencies to isolate | Required Core API | Complexity |
| --- | --- | --- | --- | --- |
| Bookmarks and recent history | features/bookmarks/, recent/ | P0, Documents, settings and P3 selection | Scoped history, bookmark groups, reveal and open intents | Medium |
| Notifications | features/toast/, features/ui/{SnackbarHost.svelte,snackbar.store.ts,DeleteSnackbar.svelte} | Settings, delete feedback and application messages | Subscribe to notices, acknowledge or request undo by operation ID | Medium |
| Settings views | features/settings/{settings-modal.svelte,select-field.svelte,ui-scale-control.svelte,settings_group.json} | Settings schemas, preview preferences and scale service | Schema discovery, validated preference patches, scale range and change events | Medium |
| P1 drives and pinned folders | P1/ including MyPCPanel.svelte, features/panels/{EnhancedMyPCPanel,PinnedFoldersPanel}.svelte | mypc and pinned stores, thumbnails and tree focus | List drives, resolve pins, request thumbnails and navigate | High |
| Converter | file-converter/converter-v1-0/ except backend.rs | Panel selection, folderTree, Home, PDF and Office callers | Discover formats, validate destinations, start, cancel and observe conversions | High |
| Global Search | global-search-v1/ including global-search.svelte and services/search.service.ts | P2 root, P3 editor, dirty buffers, ignore rules and Office path helpers | Search and cancel, folder picker, metadata, bounded reads, open and save intents | High |
| Code editor | P3/Preview/{code-editor.svelte,codemirror/,text-encoding.ts,text-save-copy.svelte} | CodeMirror, Office font defaults, preview preferences, search and panel visibility | Document snapshot, dirty revision, encoding, save and save-copy with conflict checks | High |
| File Compare | compare-v1/ including main.svelte and service.ts | Tabs, folderTree, P3 buffers and Office documents | Compare text, stamp, pick file, save, export and close veto | High |

Search must replace direct get_file_info, read_text_file, read_text_slice and pick_folder_dialog calls. The editor must replace direct save_file_base64. Keep shared path and match-mode contracts available when Search or the editor is disabled.

### Wave 3 — Separate shell contributions and file panels

| Block | Source ownership | Dependencies to isolate | Required Core API | Complexity |
| --- | --- | --- | --- | --- |
| Navigation and toolbars | features/{navbars/,navigation/,toolsbar/} | Keyboard routing, P2/P3 selection, clipboard, comparison and converter | History, focus, command discovery, breadcrumb navigation and copy-path intent | High |
| Clipboard and file actions | features/{clipboard/,delete/}, api/delete.ts | panelClipboard, transfer jobs, status bar and delete notices | Scoped clipboard, delete confirmation, transfer, cancellation and undo receipts | High |
| Status bar and shelf | features/statusbar/ | Tabs, clipboard, theme, comparison, selection and jobs | Read-only active context, progress events and registered actions | High |
| Tab strip and groups | features/tabs/ except window-controls.svelte | DB, Search, P0, P2, Compare and active tab stores | Host-owned tab IDs, reorder, group persistence, restore and dirty-close decisions | Very high |
| P0 sidebar | features/sidepanel/ except terminal files below and p0-bridge.ts | Bookmarks, tab state, Home, comparison, converter and panel preferences | Slot discovery, visibility, navigation, focus and preferences | High |
| P2 tree and file browser | P2/, folderTree/, folderViews/, components/view/, features/panels/ remainder including NavigableFileViewPanel.svelte | P3, keyboard, selection, watcher, sorting, view modes and context menus | Enumerate and watch scoped folders, metadata, selection, mutation intents and cancellation | Very high |
| P3 file panel | P3/ except Preview/ and compare/ | P2, shared tree, folder history, viewer selection and registries | Selection snapshots, route history, preview slots and file operation intents | Very high |
| Preview and Quick Look | P3/Preview/ remainder including P3-preview.svelte and preview-window.svelte, components/viewers/ | P3, editor, drawing, PDF, Office, detached windows and thumbnails | Viewer registration, file streams, decode limits, window lifecycle and dirty-close checks | Very high |
| Folder comparison and transfer UI | features/compare/, P3/compare/, features/panels/{p23-actions-panel.svelte,p23-transfer-validation.ts} | Both file panels, selection, compare filters, clipboard and status | Paired roots, folder diff, transfer plan, confirmation, progress and cancel | Very high |

Keep P2 and folderTree together for the first release. Preserve separate ownership for the two p23-actions-panel.svelte paths within the same comparison package. Verify which P3/compare/ exports are reachable before including them. Extract shell controls from active tab and panel state without creating a second source of truth.

### Wave 4 — Documents, sessions and privileged features

| Block | Source ownership | Dependencies to isolate | Required Core API | Complexity |
| --- | --- | --- | --- | --- |
| Documents home and drafts | office-v1-2/{documents-v1-1/,documents/} | Active documents-v1-1/home.svelte, older documents/open types, recent files, bookmarks, Compare and Search | Document discovery, draft revisions, autosave, trash, recovery and open | Very high |
| Office editor and preview | office-v1-2/ remainder including office-editor.svelte, office-preview.svelte and office-client.ts, excluding font-defaults.json | OpenDoc, document locks, P3, Compare, font defaults and drafts | Versioned Office session, render, edit, assess save, save-copy and release | Very high |
| PDF workspace | features/{pdf-js-v2/,pdf-workspace/}, P3/Preview/{pdf-toolbar.svelte,use-pdf-zoom.svelte.ts} | Preview host, renderer, annotations, Office fonts and converter | Bounded document reads, worker assets, annotation writes, export and print | Very high |
| Drawing workspace | P3/Preview/drawing/ | Preview surface, tools, input routing, selection and undo | Canvas slot, scoped assets, pointer and keyboard focus, revisioned save and export | High |
| DB1Hub | db1hub/ except P4 files below | DbHubLayout, database tabs, connection profiles, query lab, schema and reference packs | Opaque connection handles, credentials via native provider, query, cancel, result paging and import/export | Very high |
| P4 AI | db1hub/{panels/P4-AIPanel.svelte,ai/,stores/ai-chat.store.ts} | Both P4 hosts, activeConnection, queryHistory, activeRole, driver prompts and future tool providers | Scoped context, provider streaming, session history, cancellation, tool approvals and audit | Very high |
| System workspace | ~/src/system-v1-0/ frontend remainder including workspace.svelte | Home, shared history, app inventory, disk, privacy, scans and cleanup | OS capabilities, inventory, scan progress, preview destructive actions and confirm execution | Very high |
| Startup manager | ~/src/startup-app-v1-0/, ~/src/system-v1-0/startup-apps.svelte | System workspace, startup history and OS approval state | List entries, validate change, request approval and return change receipt | High |
| Registry and snapshots | sysWatch/{registry.api.ts,registry.store.ts,registry.types.ts,snapshot-report.svelte,sys-watch-panel.svelte} | Tab1Layout, stores and direct registry invokes | Snapshot lifecycle, diff, preview cleanup and approve changes | Very high |
| P0 terminal | features/sidepanel/{terminal-panel.svelte,terminal.store.svelte.ts,terminal-history.test.ts,run-control.svelte} | p0-bridge.ts, active folder, history and P0 state | Host-approved execution, restricted working directory, output, stop and audit. Keep disabled without explicit grants | Very high |

### Remaining ownership and gaps

- **Host and shared dependencies.** Phase 4 owns boot and layout, features/resizer/, features/tabs/window-controls.svelte, features/sidepanel/p0-bridge.ts, settings persistence, features/languages/i18n.ts, remaining features/ui/, ui/, remaining components/, keyboard/, services/, shared/, stores/, system/, tauri/, settings/ and ~/src/taskflow/. Retain one copy of runtime stores, templates and registries. Split presentation from state before releasing tabs, P0 or notifications. Keep notUsedFiles/ErrorReportDialog.svelte reachable for App.svelte recovery despite its folder name.
- **Future AI tools and Code Map.** No matching FilesUP runtime block was found. Plan separate very-high-complexity Wave 4 integrations using D:/fractalApp/src/ai-tools/{ai-tools-v1-0/,code-map/code-map-v1-1/}. Keep tools/idx/ as repository tooling. Require workspace grants, index freshness, bounded source reads, verified transaction approval and native storage support. P4 must work with unavailable tools hidden. No donor code is included in the current file count.
- **No independent package yet.** ~/extensions/_lib/ provides helpers only. No standalone extension entry or theme pack was verified. Keep app icons, changelog, static/gs-* artifacts, crash recovery and native inputs with the app until a consumer and contract are verified. Exclude dev routes, workshop, backup variants and fixtures from releases. Do not infer runtime activation from filenames.
- **Release gate for each row.** Resolve the production entry and transitive imports, assign the existing registered ID where available, document external libraries and minimum host version, eliminate direct native access and peer internals, then test absent peers, denied grants, data compatibility, upgrade and rollback. Validate both P4 hosts and existing Office drafts before enabling replacements.

### Required migration — fractalApp AI into FilesUP P4

- [ ] Map `D:/fractalApp/src/p4` and external dependencies. Duplicate and adapt its AI functionality as a FilesUP-owned versioned block with a registered ID, manifest, public entry and tests.
- [ ] Audit `src/lib/db1hub/panels/P4-AIPanel.svelte` in both `src/lib/layout/AppLayout.svelte` and `src/lib/db1hub/shell/DbHubShell.svelte`. Preserve existing DB context, events, layout and saved sessions. Define a rollback adapter.
- [ ] Map chat tabs, sidebar, history, model and prompt routing, context preparation, skills, tool runner, change previews, protocol export, cancellation and recovery. Identify provider, storage, credential and Rust services required from Core.
- [ ] Connect shared AI tools and Code Map through scoped permissions. Preserve approval flows and workspace isolation. Keep credentials outside packages.
- [ ] Reuse FilesUP UI templates, IDs, logging and path helpers. Localize en/ru/zh/ja/es.
- [ ] Test both hosts, session compatibility, denied actions, streaming, cancellation, package upgrade and rollback before switching the active entry.

## Phase 6 — Design target architecture

- [x] Design the target directories, source manifests and runtime ownership model.
- [x] Define host contracts, dependencies, compatibility, state migration and failure behavior.
- [x] Specify one active version per registered block across windows and panels.
- [ ] During implementation, validate these decisions with the Phase 5 language and Home pilots. Keep the registry, parent composition and panel documentation synchronized.

### Target layout

Proposed paths below are relative to the repository root unless marked as runtime storage. This design creates no directories or IDs. Retain Phase 4 installed entry points and Phase 5 feature ownership. Move one verified feature at a time.

| Location | Responsibility |
| --- | --- |
| src/app.html, src/routes/, src/lib/app/, src/lib/layout/ | Boot, recovery, fallback navigation and stable slots. The parent requests the selected contribution by registered ID and renders a fallback when unavailable. |
| src/lib/core/blocks/ | Proposed host registry adapter, slot mounting, shared runtime, lifecycle and event routing. Reuse existing panel and settings registries. |
| src/lib/core/contracts/ | Versioned public types, payload schemas, errors and capability descriptions. No imports from feature implementations. |
| src/lib/tauri/, src/lib/system/async/ | Existing CoreBridge transport and operation policies. Add package authorization at the native boundary. |
| src-tauri/src/blocks/ | Proposed native verifier, dependency resolver, grant checks, immutable package storage, activation journal and recovery. Register through src-tauri/src/lib.rs. |
| src/lib/<area>/<name>-v<major>-<minor>/ | One active source folder per feature. Keep existing owning area paths where possible. Home can retain src/lib/home-page/homepage-v1-0/. Do not rename legacy folders solely for consistency. |
| Block folder | Required block.manifest.json, index.ts for executable blocks or catalog entry for data, README.md and tests/ or gate.ts. Keep private UI, services, translations and migrations local. Expose only the declared public entry. |
| Runtime app data — blocks/packages/<validated-key>/<version>/<digest>/ | Immutable verified releases. Core derives safe storage keys from registered IDs. Never use a manifest string directly as a filesystem path. |
| Runtime app data — blocks/selections/ and blocks/state/ | Core-owned active and previous generation records, pending transaction journal and block state references. Keep user documents, credentials and original settings outside package folders. |

Folder revisions stay in Git. Preserve older standalone versioned panel and composer files for source rollback. Production uses only the selected entry, including when a bundled fallback exists. Different windows may mount separate instances of the same version. A source folder, import or installed archive never overrides the active selection by itself.

### Manifest contract

Use fractalApp's block.manifest.json as the starting point. The fields below are proposed FilesUP schema requirements. Validate the source manifest at build time and the signed release metadata again in Core. A package cannot declare itself active.

| Fields | Required meaning and validation |
| --- | --- |
| schemaVersion, id, name, owner, type, version | Supported manifest schema, canonical ID validated against its owning registry, display name, accountable owner, UI/service/data kind and exact semantic version. Reject unknown IDs, duplicate ownership or a changed identity on upgrade. |
| entry, contributions | Relative public source entry and registered slots, services or data catalogs. Build resolves the shipped entry and assets. Reject absolute paths, traversal, undeclared contributions and executable entries in data packs. |
| coreApi, runtime, platforms | Supported host API range, required shared runtime contract and supported OS/architecture where relevant. Declare compatibility with the host's Svelte runtime for in-process views. |
| dependsOn, optionalDependencies, provides | Registered service or block IDs with bounded version ranges, optional behavior when missing and exact exported contract versions. Declare one selected provider per required service. |
| permissions | Minimum typed operations and resource scopes. Separate required from optional grants. A declaration requests access. Core decides effective access for the active user, workspace and window. |
| state | Ownership scope, current schema, readable versions, migration steps and rollback strategy. Explicitly mark stateless blocks. Preserve existing storage keys and protocol IDs. |
| gates, health, rollback | Required test evidence, readiness criteria, timeout, recovery support and previous compatible release hint. Core chooses a verified local fallback from its own history. |
| Release binding | Phase 7 binds the manifest, compiled entry, assets, digests and signer to one immutable release. Reject a different payload reusing an installed ID and version. |

For the Home pilot, retain the existing home-page.svelte implementation behind a future public entry. Resolve its ID and slot from the owning registry before packaging. Request history, supported formats, navigation and picker actions. Treat converter availability as optional. Home owns no document contents. For a locale pack, validate the catalog against bundled defaults and load no JavaScript.

### Core API v1 and dependency rules

The eight Phase 4 service families form the public surface. The following rules apply to every call and event.

| Contract | Host and block obligations |
| --- | --- |
| Lifecycle | Core validates the complete selection before loading code. Prepare receives scoped services and a read-only state snapshot. Mount receives a host-owned slot and instance context. Ready confirms usable UI or service. Before close may report dirty work. Dispose cancels operations, releases handles and removes subscriptions. Repeated disposal is safe. |
| Requests | Use a versioned operation and validated payload. Core supplies verified caller identity, instance, window, workspace, request ID and cancellation. Return typed data or a stable error with trace reference. Discard late results from a disposed instance. Require revision checks for writes and explicit retry decisions for uncertain outcomes. |
| Events | Publish versioned immutable payloads through registered topics. The host scopes subscriptions and returns a disposer. Consumers obtain current state from a snapshot and refresh after missed revisions. Use acknowledged requests for commands and writes. |
| UI and state | One host owns focus, shortcuts, tabs, selection, theme, locale and dirty-document coordination. Blocks consume snapshots and submit intents. Never import another block's private store, Svelte component, Rust command string or filesystem path. |
| Security | UI → CoreBridge → Policy Engine → Rust. Validate identity, grant, scope and arguments at each native call. Revoke handles on unload. Shared-runtime execution is limited to trusted first-party code. A shared WebView cannot isolate hostile scripts. Require isolation and a restricted message bridge before supporting untrusted code. |

Resolve required dependencies as a directed acyclic graph before staging. Reject missing providers, conflicts and cycles with the dependency chain. Start providers first and dispose consumers first. Optional dependencies cannot be required for startup. Disable their actions when absent or incompatible. Resolve against the installed host and verified local releases, then persist exact IDs, versions and digests in one selection. Never fetch or activate dependencies implicitly.

Apply these rules to known cycles. P2 and folderTree initially share one release. P3 and Office exchange document handles through Core. Search sends an open intent and receives bounded preview data. P4 consumes optional DB context and tool capabilities through the host. DB1Hub must still open without P4, and P4 must still support chat without Code Map.

### Compatibility decisions

- Keep application build, Core API, manifest schema, block release, service protocol and stored-state schema versions separate. A folder suffix records major and minor only. A patch updates the manifest release without creating another source folder. Compatible additions bump minor. Breaking changes bump the affected major.
- Use explicit bounded ranges. For example, a block requiring Core API >=1.2.0 and <2.0.0 accepts 1.3.0 only if all required operations, runtime contracts, platform checks and grants also pass. Reject 1.1.0 and 2.0.0. Do not infer compatibility from the FilesUP app version.
- A compatible feature release may update alone. A breaking provider change requires compatible consumers in the same verified selection or continued support for the older contract. An absent native operation, new host trust mechanism or incompatible runtime requires an application update first.
- Revalidate on app upgrade and downgrade. Keep the current working selection if a candidate fails. If the installed Core can no longer load it, use a compatible bundled selection or safe mode. Never silently replace a newer state schema with defaults.

### State ownership, migration and rollback

1. **Inventory ownership.** Preserve src/lib/settings/registry.ts handles and existing module settings and session filenames. Keep global theme and language in settings.json. Keep panel sizes, session layout and shared bookmarks in their existing host storage until an explicit handoff. One writer owns each key. P4 must not migrate unrelated DB1Hub preferences.
2. **Preflight.** Compare each stored schema with the candidate reader and available ordered migration steps. Resolve all affected dependencies together. Reject missing steps, unsupported downgrades, insufficient storage or unresolved dirty documents before activation.
3. **Quiesce and checkpoint.** On restart, stop old writers, flush approved changes and record the current selection, state revisions and checksums. Preserve existing Office autosaves, draft identity and document locks. Never roll back user documents, external databases or provider credentials as part of package recovery.
4. **Migrate a copy.** Apply deterministic, restart-safe steps to a separate generation through scoped storage. Validate schemas, ownership, references and record counts. Keep the original intact. No external writes or network side effects during migration.
5. **Activate atomically.** Journal the pending selection and its state references. Run readiness checks with external mutations disabled. Publish one durable generation pointer for code and state after every required block passes. Only then enable normal writes and notify windows.
6. **Recover without losing edits.** On pre-commit failure or interruption, restore the previous generation. After new writes, downgrade only if the older reader accepts current data or a verified reverse migration preserves it. Otherwise retain the newer data, block downgrade and offer recovery or export. Keep the previous verified release and checkpoint until recovery is proven.

### Acceptance checks for implementation

- [ ] Validate malformed manifests, duplicate IDs, invalid entries, incompatible API ranges, missing dependencies, cycles, revoked permissions and absent optional providers.
- [ ] Test one active version across multiple windows, failed readiness, restart during each migration step, repeated recovery and downgrade after new writes.
- [ ] Verify language fallback, Home without converter, P2/P3 selection, Office drafts, DB1Hub with P4 disabled and P4 with Code Map unavailable. Confirm safe mode works without loading any package.

## Phase 7 — Design package lifecycle

- [x] Specify standalone builds, package contents, signed release metadata and verification order.
- [x] Design online and offline delivery, staging, activation, updates, removal and recovery.
- [ ] Implement and exercise the failure matrix below before enabling package delivery.

### Delivery model

Proposed v1 defaults apply to the Phase 5 inventory. Core alone installs and selects releases. The management UI sends requests through CoreBridge and Policy Engine to Rust. Opening an installer or checking for an update never executes package code. Installation makes a verified release available. Activation changes the selected generation on restart.

Use fractalApp's scripts/build-global-search-package.mjs and src-tauri/src/global-search/update.rs as references for host imports, standalone output, signed metadata, digest checks and bundled recovery. FilesUP needs a registry-aware loader for multiple blocks. Do not inherit the test key, loopback feed or hard-coded Global Search ID.

### Standalone build and publication

1. Select one registered block and exact release version from a clean source revision. Pin the toolchain, lockfile and host contract version. Resolve only its public entry, owned assets and declared dependencies. The block build must run without compiling the FilesUP executable or sibling panels.
2. Compile UI or service code for the supported WebView. Externalize the shared Svelte runtime and host adapters through the approved import map. Bundle private dependencies locally. Reject unresolved imports, peer internals, raw Tauri imports, remote scripts, native binaries and install hooks. Data packs accept only schema-validated resources.
3. Run manifest validation, type checks, focused tests and a host harness covering mount, ready, dispose, denied grants and missing optional peers. Exercise a previous-state fixture and rollback. For data packs, test invalid keys, fallback and parsing instead of mounting UI.
4. Produce deterministic archive contents using sorted paths, normalized timestamps and pinned compression settings. Record source revision, build inputs, dependency licenses, gate results and digest in release provenance. Rebuild independently and compare digests before signing.
5. Publish immutable artifacts first, then signed repository metadata with the new timestamp last. A changed artifact requires a new version. Keep the last known-good release available. Separate development and production repositories, signing authority and app trust roots.

### Package format and trust

| Proposed artifact | Contents and rules |
| --- | --- |
| .filesup-block | One ZIP archive per block release. Root block.manifest.json carries the Phase 6 contract with compiled entry paths. Include payload/ for executable modules and scoped CSS, assets/ for local resources, licenses/ and a files.json inventory of every other file with byte length and SHA-256. Data packs have no executable payload. |
| Signed release record | Use a signed TUF targets entry binding the archive path, length and SHA-256 to the registered ID, exact version, channel, package format, manifest digest, host compatibility and platform. Require agreement with the embedded manifest. Keep the signature outside the archive to avoid self-reference. |
| .filesup-offline | Portable ZIP containing repository metadata, required root rotations and one or more exact target archives, including required dependencies unavailable on the destination. Optional peers may be omitted. The outer container is untrusted transport. |
| Installed receipt | Core records verified ID, version, digest, signer role, repository metadata versions, installation time, applicable grants and gate outcome. Keep active selection and user state separate from immutable artifacts. |

Use a maintained implementation of [The Update Framework](https://theupdateframework.github.io/specification/latest/) for repository verification and established library support for [Ed25519](https://www.rfc-editor.org/rfc/rfc8032). Proposed production policy uses a bundled trusted root with two of three offline root keys required for rotation. Delegate release signing by channel and block scope. Keep private keys outside source, build artifacts and clients. Rotate roots in sequence with authorization from both old and new thresholds. Core persists trusted metadata versions independently of package rollback.

### Verification and installation

1. **Acquire.** Online checks use the configured HTTPS repository. Offline import reads the selected local bundle without network fallback. Apply limits to metadata, archive size, entry count, expanded size and compression ratio before allocation or extraction. Copy external input into private staging and verify that copy.
2. **Establish trust.** Start from the installed root. Verify root updates, timestamp, snapshot, targets and applicable delegations, including expiry, version progression, thresholds and target authorization. Reject stale metadata, invalid time or a missing trust chain. An offline bundle cannot introduce its own trusted root. Request refreshed media if expired. Offline verification cannot learn about newer revocations until trusted metadata arrives.
3. **Verify bytes.** Match signed archive length and digest before unpacking a target. Reject absolute paths, traversal, links, device names, alternate data streams, duplicate or case-colliding paths, unexpected files and unsupported formats. Check every inventory entry and the manifest digest. No arbitrary extraction into the app, workspace or live package tree.
4. **Resolve.** Validate the Phase 6 compatibility graph against the complete proposed selection. Show the version change, dependency changes, new grants, state migrations and restart requirement. Block missing required dependencies or denied required grants. Never silently broaden permissions. If offline media is incomplete, list missing IDs and ranges and leave the active selection untouched.
5. **Install.** Serialize management operations across windows. Check free space for staging, state checkpoints and fallback. Promote verified content on the same volume into the Phase 6 immutable store. Identical ID, version and digest is a no-op. Reject conflicting bytes for an existing release. A failed group install cannot select a partial graph.

### Activation and updates

| Transition | Core behavior |
| --- | --- |
| Available → staged → installed | Validate without running code. Cancellation discards incomplete staging. Existing windows keep their current generation. |
| Installed → pending restart | Record the exact proposed graph, approved grants and previous generation in the journal. Allow cancellation before shutdown. Defer restart while unsaved work or native operations remain unresolved. |
| Pending → trial | On next boot, recheck installed hashes, current trust decisions and host compatibility. Run Phase 6 copy-on-write migration. Start providers first in a restricted trial. No normal user writes until commit. |
| Trial → active | Require bounded readiness, valid registrations, responsive host and successful state reads. Validate data catalogs without executing code. Commit one generation pointer for code and state, then enable writes. All windows follow that generation. |
| Trial → failed | Record the reason, quarantine the failed digest, restore the previous selection and avoid retry loops. A crash before commit counts as a failed trial. |
| Active → disabled or removed | Check required consumers, offer a compatible replacement or disable the affected set together. Apply on restart. Remove only unreferenced releases. Preserve user data unless separately requested. |

Default to user-initiated checks and explicit activation. Resolve updates within the selected channel and supported ranges. Never silently downgrade or install prereleases. Recheck the selected graph after a whole-app update. A new native operation or unsupported Core API requires an app release. Failed update checks leave working local packages available offline. Expired feed metadata prevents new installs. A known revoked or blocked digest must never run.

### Rollback and recovery

- **Automatic.** On failed trial, invalid installed bytes or repeated boot failures, select the previous verified compatible generation. Revalidate grants, dependencies, revocations and state readability. If no safe generation exists, enter the installed recovery shell with optional packages disabled.
- **Manual.** Show the requested version, affected consumers and state consequences. Prefer a retained verified release. A re-downloaded older release must be authorized by current signed metadata. A downgrade changes selected code only through the normal staged transaction. Never rewind trusted repository versions or revive revoked permissions.
- **After edits.** Preserve current documents, database contents, settings and drafts. Follow Phase 6 reverse-migration checks before switching readers. If the old version cannot read newer state safely, keep the data intact and offer recovery or export.
- **Interruption.** On startup, reconcile the journal with the durable generation pointer. Before commit discard the abandoned trial. After commit finish bookkeeping without replaying migrations or external writes. Retain active, pending, previous and recovery-referenced artifacts during cleanup.

### Implementation acceptance matrix

| Exercise | Expected result |
| --- | --- |
| Clean standalone Home build and language pack build | Repeatable digests, no application rebuild, valid host harness and no executable locale content |
| Unsigned, tampered, wrong-channel, expired, revoked or replayed release | Reject before activation, retain existing trusted selection and record a diagnostic |
| Malformed archive, path collision, oversized expansion or disk exhaustion | No writes outside staging, no partial selection and recoverable cleanup |
| Air-gapped install with full, incomplete and expired media | Full set installs without network calls. Others identify the missing dependency or trust issue |
| Conflicting provider, unsupported host, denied grant or concurrent installer | No mixed graph or permission escalation. Keep prior generation |
| Crash during extraction, migration, readiness or pointer commit | Restart resolves to one complete generation, preserves drafts and prevents repeated failed activation |
| Manual downgrade after edits, failed fallback and disabled P4 | Preserve newer state, enter safe mode when necessary and keep DB1Hub usable without AI |

## Phase 8 — Prepare migration roadmap

- [ ] Select a low-risk pilot, baseline behavior, estimate effort and order incremental extraction by independence and complexity.
- [ ] Define acceptance criteria and rollback checkpoints per block. Schedule P4 after shared host and tool contracts are verified.
- [ ] For future Svelte moves, compare original, projected and actual diagnostics. Keep moves and required reference edits in one journaled transaction. Test preview, apply, undo, stale inventory, dirty buffers, stalls and rollback in Windows WebView.

## Phase 9 — Architecture documentation

Keep this checklist in PLAN. Proposed supporting files under .ai/ follow.

- [ ] version-block-architecture.md
- [ ] project-analysis-tools.md
- [ ] core-boundaries.md
- [ ] block-inventory.md
- [ ] block-dependencies.md
- [ ] block-package-specification.md
- [ ] migration-roadmap.md

## Phase 10 — Implementation and verification

- [ ] Complete Phase 2 tooling and run the cached audit before application changes. Finalize Core and package classifications.
- [ ] Implement stable infrastructure, migrate the pilot and verify independent updates and rollback.
- [ ] Migrate P4 and remaining blocks incrementally. Run focused tests, project checks, builds, native checks where applicable and smoke tests. Verify retained data, fallback entries and the complete application.
