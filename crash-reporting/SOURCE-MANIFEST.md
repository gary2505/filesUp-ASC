# Source-to-destination manifest

These are adapted extractions rather than byte-for-byte copies. Retain the root MIT notice in `crash-reporting/LICENSE`. Paths are relative to the FilesUP repository root.

| Original source / reference | Destination | Adaptation |
| --- | --- | --- |
| `src/lib/system/bug/bug-reporter.ts` | `crash-reporting/core/capture.ts` | Injected providers, versioned immutable schema, first-cause capture and provider isolation; FilesUP store binding remains in the original host module. |
| `src/lib/system/telemetry/telemetry-service.ts` | `crash-reporting/core/buffer.ts` | Policy-aware redacted bounded retention without application logger dependency. |
| `src/lib/features/settings/settings.ts`, `settings_group.json` | `crash-reporting/core/policy.ts` | Pure explicit policy for existing `off`, `crashOnly`, `crashPerf`, `full` values. No settings store copied. |
| `src/lib/app/App.svelte` classification/actions | `crash-reporting/core/classifier.ts`, `core/actions.ts` | Typed cancellation/fatal context; bounded encoded mail reference and injected copy/download/draft actions. No app manager copied. |
| Raw payload serialization in `bug-reporter.ts` | `crash-reporting/core/serialization.ts` | New allowlist/redaction and depth/node/string/UTF-8 bounds with hostile-value normalization. |
| `src/app.html`, `src/lib/system/boot/safety-net.ts`, `src/lib/app/main.ts` | `crash-reporting/fallback/shell.js`, `fallback/template.mjs`, `fallback/view.html`, `fallback/styles.css` | Independent inline shell and reusable markup/styles, first-fatal latch, configurable watchdog and boot-loop recovery. `svelte.config.js` injects these into a generated app template before application imports. |
| `src/lib/notUsedFiles/ErrorReportDialog.svelte` | `crash-reporting/adapters/svelte/ReportDialog.svelte` | One reusable legacy Svelte/DaisyUI dialog accepts injected capture/review/storage callbacks. Original source is now the FilesUP wrapper, without duplicated dialog UI. |
| `src/taskflow/runtime/write-bundle.ts`, `src/taskflow/core/runtime.ts` | `crash-reporting/adapters/tauri/index.ts` | Injected invoke adapter verifies storage status and report identity. Both taskflow paths reuse the host wrapper; legacy markdown is minimized before IPC. |
| `src-tauri/src/debug/debug_bundle.rs`, `src-tauri/src/exlog.rs` | `crash-reporting/adapters/tauri/native/mod.rs`, `native/debug_bundle.rs`, `native/report_storage.rs` | One framework-neutral native implementation: bounded atomic storage, categorical logs, panic capture and rotation. Tauri commands remain thin wrappers in `src-tauri/src/debug/mod.rs`; app initialization/registration stays in `lib.rs`. |
| No original native test host | `crash-reporting/adapters/tauri/native-tests/{Cargo.toml,Cargo.lock,lib.rs,.gitignore}` | Independent Rust host imports the same native implementation. Native tests share the actual TypeScript JSON contract fixture in `tests/fixtures/native-contract.json`. |
| `src/lib/system/bug/bug-reporter.test.ts` | `crash-reporting/tests/core.test.ts` | Extended isolated policy, serialization, capture and action cases; existing host aggregation test remains. |
| No original host | `crash-reporting/examples/minimal-host/host.ts`, `host.test.ts` | Second entirely injected host demonstrates portability. |
| Repository `LICENSE` | `crash-reporting/LICENSE` | MIT license notice retained verbatim. |

Public TypeScript entry point: `crash-reporting/core/index.ts`. Copy all seven `core/*.ts` files together. Copy the four fallback source files together, plus `template.mjs` for the SvelteKit build adapter. Optional Svelte and Tauri adapters require their documented host dependencies; the native modules have no Tauri dependency. Tests/configuration are optional distribution files. Application managers and settings/session stores remain host integration references.
