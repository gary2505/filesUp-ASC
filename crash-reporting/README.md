# Portable crash reporting

The framework-neutral TypeScript core has no runtime dependencies. FilesUP supplies settings, bounded evidence providers, operation recovery and optional native storage; the standalone fallback can operate before any application import. This folder is an extraction boundary, not a replacement file-operation manager.

## Configuration and integration

1. Copy the files in [SOURCE-MANIFEST.md](SOURCE-MANIFEST.md), preserving [LICENSE](LICENSE). The core needs TypeScript 5.6 or later and an ES2021 environment with `TextEncoder`; tests use Vitest 3.2.4. The FilesUP adapters use Svelte 5 legacy syntax, SvelteKit 2.53, DaisyUI 4.12 and Tauri 2.10. No Tauri plugin is required.
2. Include `fallback/shell.js` in the document head before generated application imports; include `view.html` and `styles.css` too. `fallback/template.mjs` injects these into the FilesUP SvelteKit template. Static hosts can add `getRecoveryCspHashes(templatePath)` values to their existing CSP script/style directives. SSR hosts may explicitly configure `{nonce:true}`; nonce placeholders cannot be used with static prerendering. No unsafe-inline policy is added. Configure application/build identity, recipient, watchdog interval, healthy interval and boot-loop threshold. Defaults are 180 seconds, 30 healthy seconds and three unsuccessful boots.
3. Create a reporter with non-sensitive `sessionId` and `buildId`, and inject synchronous `logs`, `telemetry`, `operations` and optional `native` providers. Providers return bounded plain arrays/objects; operation entries use `phase`. The reporter catches provider failures independently and never executes diagnostic getters or `toJSON`.
4. Call `setPolicy` only after settings are known. Use `DiagnosticBuffer` or `sanitizeEvidence` before retaining diagnostics in host buffers, not only when exporting them. On policy change purge existing host buffers and invalidate reviewed snapshots. Providers must not do network I/O or begin new file operations.
5. Capture once, display `snapshot.json`, then call `reviewComment(snapshot, text)` after an explicit review action. Preview, copy, download, local save and email reference must all use that returned snapshot. Editing comments invalidates UI review; changing privacy settings invalidates the reporter snapshot. `reviewNative` requires full diagnostics and explicit host consent, enriches the same report ID and returns an unreviewed snapshot for another preview.
6. Inject action functions with `createReportActions`, passing `reporter.isCurrent` as the validator. Clipboard/download failures remain visible. Email opens a bounded encoded draft containing only a short report reference; opening and delivery cannot be confirmed. External export always requires an explicit user action.
7. A native host may call `write_debug_bundle({ md: snapshot.json })` and must inspect `{ ok, path, bytes, error, reportId }`. `create_debug_report_id` supplies a backend UUID for capture while IPC is healthy; unique backend storage IDs prevent overwriting even repeated saves of the same reviewed report. Local paths belong in action feedback only. Register the thin command wrappers shown in `src-tauri/src/debug/mod.rs`; `init_directory(appData/diagnostics)` runs before native logging. Native dependencies are serde 1, serde_json 1, once_cell 1 and uuid 1 with v4; the extracted Rust modules do not import Tauri.

```ts
import { createReporter, DiagnosticBuffer } from './core';

const logs = new DiagnosticBuffer('logs');
const policy = { settingsLoaded: true, telemetryEnabled: true, crashReportLevel: 'crashOnly' };
logs.setPolicy(policy);
const reporter = createReporter({
  sessionId: crypto.randomUUID(),
  buildId: 'example-1',
  providers: { logs: () => logs.snapshot(), operations: () => [] }
});
reporter.setPolicy(policy);
const evidence = reporter.capture(new Error('synthetic failure'), { fatal: true });
// Show evidence.json and the redacted comment preview before the explicit review action.
const reviewed = reporter.reviewComment(evidence, 'The preview stopped responding');
```

## Policy matrix

| Settings | Local report | Logs / operation metadata | Telemetry | Native tail / reviewed comment |
| --- | --- | --- | --- | --- |
| Not loaded | Category only | No | No | No |
| `off`, either telemetry setting | Disabled | No | No | No |
| Telemetry off, any enabled report level | Category only | No | No | No |
| Telemetry on + `crashOnly` | Minimized | Yes | No | Comment only |
| Telemetry on + `crashPerf` | Minimized | Yes | `perf.*` / `performance.*` only | Comment only |
| Telemetry on + `full` | Minimized | Yes | Yes | Optional native consent; comment |

All local diagnostic persistence uses the same policy. Turning diagnostics off purges disallowed in-memory evidence. There is no automatic external delivery. Existing records use bounded local retention rather than being silently attached to a report.

## Evidence and limits

Schema 1 includes report/session/build identity, timestamp, typed category, the original first category, independently captured provider status, allowlisted logs/telemetry, active operations and at most 20 recent completed operations. Standard error type and scrubbed code can be included; raw error messages, stack traces and arbitrary diagnostic free text are omitted. Unknown object fields are discarded. Native diagnostic text remains omitted unless supplied as explicit categorical events. Comments are sensitive: explicit review limits and redacts them, and they are unavailable when diagnostics are disabled.

Default normalization limits are 64 KiB UTF-8, depth 7, 1,200 visited nodes, 60 entries per collection and 1,024 characters per string; hard ceilings prevent disabling those limits. Traversal and string budgets apply before JSON allocation. Accessors, unsupported values, BigInt, cycles and truncation have explicit markers. Oversized report evidence is dropped while retaining the schema, identity and first category. Tiny custom report limits below the minimal envelope fail explicitly; the standalone shell remains independent. Hosts must keep injected providers bounded too: no JavaScript library can safely preempt a provider or Proxy trap that never returns.

Included channels: injected application log-store events, permitted telemetry, operation metadata and optionally consented native categorical evidence. Missing channels: browser console output unless the host deliberately provides it, arbitrary file contents, full paths/URLs, raw native messages and full stack traces. Redaction minimizes exposure and cannot identify every secret in user-authored text; review the complete frozen JSON before export.

The native writer publishes a unique app-data record through a same-directory temporary file, syncs before rename, and retains up to ten reports within 2 MiB for seven days (256 KiB per report); startup also removes abandoned temporary files and expired records. Retention cleanup failures after successful publication return `ok:true` with an explicit maintenance error. Native evidence retains at most six previous categorical files, each limited to 64 KiB, for seven days. Restart persistence is tested separately from power-loss durability. Panic capture is best effort and avoids application IPC and held logging locks. An interrupted-session marker is evidence of an interruption, not proof of a crash. Renderer event-loop stalls, native aborts, kills and power loss can bypass recovery hooks.

FilesUP fatal recovery blocks pointer/keyboard work behind the fallback and rejects new clipboard/delete/managed operations. Queued managed operations pause; read operations use their existing cooperative AbortSignals. Active copy/delete operations retain their backend completion/rollback checkpoints. Minimal mode mounts a recovery view for one launch and skips panels/session restoration, module preloads, watchers and background cache loading; it preserves saved settings/files and does not resume destructive operations.

## Validation and second host

From the repository root, run `pnpm exec vitest run --config crash-reporting/vitest.config.ts crash-reporting src/lib/system/bug/bug-reporter.test.ts src/lib/system/operations/recovery.test.ts`, then `cargo test --manifest-path crash-reporting/adapters/tauri/native-tests/Cargo.toml`. The minimal host injects in-memory actions without FilesUP, Svelte, Tauri or DOM imports. The native host imports the exact production Rust modules and validates actual frozen TypeScript JSON fixtures. The Svelte adapter has DOM tests for review/copy/save, failure handling and focus; standalone fallback tests also run in a second minimal HTML host.

Targeted automated checks cover policy levels, pre-settings collection, redaction, buffer purging, provider failure, complex payloads/Unicode, typed classification, frozen evidence, reviewed comments, encoded mail bounds and action failure. Real packaged launch/crash recovery, OS mail-handler behavior, screen-reader behavior and power-loss durability still require manual validation on supported platforms.
