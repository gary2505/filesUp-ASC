# FilesUP Office Engine API v2

Word-processing preview + paragraph text editing for **DOCX / ODT / DOC** (DOC limited),
built on the Rust engine crate `filesup-office` (`D:\filesUp\office-v1-2`, wraps the
external `casual-doc-*` crates from [CasualOffice/opendoc]; legacy `.doc` via optional
`craft-libs` feature). The standalone scratch crate that validated this design lives at
`D:\filesup-office-v1-2-poc` — tests + demo proofs only, **not** part of the app build.

## Layer diagram

```
P3-preview.svelte (navbar: File menu + office buttons + zoom in bottom row)
  │  <OfficePreview exposeToolbar bind:toolbarActions>
  ▼
office-preview.svelte ── acquireOfficeWorkspace(path) ──► office-workspace.ts
  │                                                        (refcounted per path,
  ▼                                                         snapshot store, dirtyFiles)
office-editor.svelte (paragraph sidebar, save/discard dialogs, bottom status+zoom)
  │
  ▼
office-page.svelte ── layout/render_page ──► page PNGs
  │
  ▼
office-client.ts ── invokeOp("office_v2_*", …) ──► CoreBridge/policy (never bypassed)
  │
  ▼
src-tauri/src/office-v1-2/office-adapter.rs + session-store.rs
  │  one session per open doc, per-window registry, single import worker
  ▼
filesup-office crate (D:\filesUp\office-v1-2)
  api.rs · office-session.rs · edit-command.rs · file-io.rs · atomic-save.rs
  backends/opendoc (casual-doc-io / -model / -edit / -transaction)
```

## Commands (IPC surface)

`office_v2_open · cancel_open · info · read_blocks · read_nodes · apply ·
assess_save · save · layout · render_page · close`

## Workflow

1. **Open** — P3 detects `kind: 'docx' | 'officeDoc'` → `OfficePreview` acquires a
   refcounted `OfficeWorkspace` → client `open` → Rust parses the file into a session
   (single worker; superseded opens are cancelled) and returns `SessionInfo`
   (capabilities, findings, revision, paragraph count).
2. **View** — `OfficePage` calls `layout(revision)` then `render_page` for each visible
   page (PNG). View modes mirror the txt doc-view system: Normal (continuous scroll,
   pages render lazily via IntersectionObserver), Single page, Two pages; zoom is a
   50–200% scale. Navbar toggles Source (extracted plain text, read-only) / Preview
   (rendered pages). Paragraphs stream in windows of 200 via `read_blocks`.
3. **Edit** — "Edit text" opens the sidebar; selecting a paragraph loads it into the
   draft; "Apply paragraph" sends `apply(revision, command)` — Rust rejects stale
   revisions and returns the changed nodes. Undo/redo replay through the same channel.
4. **Save** — *Save* runs `assess_save` → source-preserving validation → `save`
   writes atomically to the original path. Same-format DOCX *Save copy…* uses the
   same writer (or exact original bytes before editing). Unsupported edits stay
   open and report why preservation was refused. Reconstruction requires the
   explicit regeneration option, a separate destination, and loss authorization.
   *Discard…* reopens the original from disk.
5. **Close** — preview close / navigation drops the workspace lease; the last lease
   closes the Rust session.

## UI hosting

- **P3 preview** (`exposeToolbar`): the editor runs chromeless and publishes two
  bindings — `toolbarActions` (navbar: Source/Preview toggle + Edit text / Undo /
  Redo / Save / Save copy… / Discard… buttons; Save / Save Copy also sit in the File
  menu above "Reveal in File Explorer") and `statusBar` (bottom status bar: engine
  status "Ready/Working…" left, page nav ‹ x/y › center, Normal/Single/Two-Pages +
  − slider % zoom right — the same `DocViewControls` cluster the txt preview uses).
- **Standalone** (`src/routes/office-poc`): no `exposeToolbar` — the editor renders
  its own filename + buttons row, page-nav bar and bottom status/zoom row.

## Gotchas

- Legacy-syntax components (runes off); reactive publishes must pass dependencies as
  function arguments (`buildToolbarActions(snapshot, showEditor, pendingDraft)`).
- Save is gated on the Rust-side assessment — the UI never decides losses are OK.
- `crypto.randomUUID()` view/request ids make superseded opens self-cancelling.

## Lossless DOCX implementation checklist

- [x] P0: Audit Save/Save copy, native transactions, package admission and atomic commit.
- [x] P0: Reproduce formatted-run, cell, whitespace and empty-node preservation failures before extending the writer.
- [x] P0: Retain the original OPC package and raw-copy unchanged compressed entries.
- [x] P0: Map parser-verified `w:t` identities, support Unicode/XML escaping, empty nodes and `xml:space`.
- [x] P1: Patch text across ordinary formatted runs and inside table cells; retain run/paragraph properties.
- [x] P1: Update source mappings after native transactions/history; reject stale revisions and unsafe boundaries.
- [x] P0: Validate the complete part inventory, unrelated uncompressed bytes and native text/formatting after reimport, before atomic commit.
- [x] P0: Keep DOCX regeneration opt-in; test matching Save/Save copy policy and refusal without fallback.
- [x] P0: Detect enforced Word protection and signature parts/references; permit exact unchanged copies.
- [x] P0: Test no-op output, repeated saves, external changes, existing destinations, signed/protected packages and malformed/oversized ZIPs.
- [x] Performance: Measure a 2,000-paragraph save and compare changed parts with the existing reconstruction path.
- [ ] P1: Implement independently verified paragraph split/merge/multiline transformations, including numbering and section-boundary rules. Currently refused safely.
- [ ] P1: Extend tracked revisions, fields, content controls, math and unfamiliar text-bearing mixed content. Currently refused safely.
- [ ] Compatibility: Open saved corpus in licensed Microsoft Word and inspect layout/repair prompts. Installed Word is blocked by activation.

### Audit evidence and architecture

`office-workspace.ts::saveOriginal` already requested `PreserveWhenSafe` after a text edit.
The previous `source-xml.rs::inspect` admitted only one text span and a small property
allowlist in top-level paragraphs; `format-export.rs::preserving_export` rejected
multiple runs, changed table blocks, nonuniform formatting and added boundary spaces.
`office-editor.svelte::requestSave` caught that refusal and `offerCopy` preselected
semantic regeneration. The backend did require assessment-bound loss authorization:
the old path was an opt-in reconstruction with a preselected option, not an
unconditional silent backend fallback. `format-export.rs::export_document` passed
`source: None` to OpenDoc's semantic exporter, which reconstructs the package.
The pre-change regression run failed six supported-edit scenarios; existing
`roundtrip::semantic_copy_assessment_lists_unsupported_docx_content` proves an opaque
element is actually removed by authorized semantic export.
Pre-change anchors: `office-editor.svelte:157`/`:160`/`:167`,
`office-v1-2/src/backends/opendoc/source-xml.rs:106`, and
`office-v1-2/src/backends/opendoc/format-export.rs:89`/`:135`.

Reuse `zip` 9.0.5, `roxmltree` 0.21 and `quick-xml` 0.41; no dependencies or public
enum/API changes. `docx-text.rs` holds source-node mapping/patch metadata; OpenDoc
remains authoritative. A native transaction updates mappings against its verified
before/after text and the native transaction's actual byte offsets (a diff alone
can misplace repeated text across a marker). Native insertion normally inherits the touching left run, or
the right run at paragraph start. A cross-run replacement inserts into the source
span at its start; output is accepted only when reimport matches native formatting.
Formatting changes that cannot be expressed by text-only patches are refused,
including replacements where native deletion removes a fully formatted run and
the editor inserts a differently formatted run. History that cannot be mapped
unambiguously is also refused; a fully restored source paragraph resets its mapping.

The selected approach changes parser-bounded text elements and only the required
`xml:space` value, retaining every other byte in the modified part. A DOM rewrite
would unnecessarily reserialize namespaces, extensions and unknown markup; a
model exporter cannot preserve features it does not understand. Both are avoided.
Tables use the existing recursive paragraph walk; a separate structure fingerprint
guards cell structure, paragraph identities/properties and section boundaries.
Bookmarks, comment markers, hyperlink edges and opaque siblings are stable source
boundaries: interior text edits are supported, crossing/ambiguous insertion is refused.
Untouched fields, drawings, VML, extensions, themes, charts, bibliography, session
metadata, headers/footers/notes, relationships and content types are copied opaquely.
Tabs, inline line breaks, active change tracking and unknown nested text are not
treated as ordinary `w:t` targets. No external resource
execution/loading capability is added.

### Findings and compatibility limits

Existing contracts express the required outcomes: `Preserved` findings indicate
verified preservation; `PreservationRisk` refuses unsupported edits; validation
errors reject output before commit; `SourceChanged` detects external original
changes; protection/signature findings identify security/preservation blocks;
`KnownLoss` plus `AuthorizationRequired` gates an explicit semantic copy. No new
public status contract is introduced.

Reported `cxnSpLocks`, `hiddenFill`, `round`, `effectExtent`, `ext`/`extLst`, theme/font
names, chart tracking, web settings, custom XML/data-store IDs and Word session IDs
are preservation sentinels, not automatically confirmed losses. Regressions compare
part bytes and exact untouched markup; XML escaping, changed `w:t` content and needed
`xml:space` are intentional local changes. Import compatibility notices describe
model limitations, not loss during a verified preserving save. The original affected
DOCX was not supplied, so its specific differences remain unclassified.

The regression suite creates synthetic packages and reopens saved output through
FilesUP. It does not establish Microsoft Word schema/layout compatibility: Word's
activation screen prevented that check. Manual artifact generation and a 2,000
paragraph timing comparison are available as ignored tests in
`office-v1-2/tests/docx-preservation.rs`; invoke them explicitly with `--ignored`.
`FILESUP_OFFICE_COMPAT_INPUT` optionally selects an external corpus DOCX and
`FILESUP_OFFICE_COMPAT_DIR` selects a fresh artifact directory. These artifacts are
excluded from the changed-source ZIP.

### Validation results (2026-11-22)

- `cargo test --manifest-path office-v1-2/Cargo.toml -j 2 --lib --tests`: 42 passed; two manual tests excluded from automatic runs.
- `pnpm exec vitest run src/lib/office-v1-2`: 15 passed, including same-policy copies, exact copies and refusal without fallback.
- Project-wide `svelte-check`: 13 unrelated errors and seven warnings outside Office; no Office diagnostics. These errors prevent a clean whole-project type-check.
- Explicit manual artifact test: complex image/table/header package and upstream `floating-chart.docx`, `wrapped-pictures.docx`, `mixed-unicode.docx` passed edit → normal Save → Save copy → part comparison → FilesUP reopen. Upstream `unknown-safe-part.docx` was rejected before editing: its original `word/document.xml` has an undeclared `w` prefix (also confirmed independently with .NET XML parsing).
- Word: installed but blocked by its product activation screen; repair prompts and visual fidelity remain unverified. No licensing/authentication interaction was attempted.
- Single development-build benchmark, 2,000 paragraphs, assessment plus save: preserving 215 ms, one changed part, 8,757-byte output; existing semantic exporter 12 ms, 11 changed/removed/added parts, 196,401-byte output (8,748-byte source). Full admission/reimport validation has a measured time cost; this is not a speedup claim. Sampled process high-water working set was approximately 21 MiB for the combined comparison; not an isolated per-writer memory measurement. No new cache or dependency was added.
## Document locks

Text and PDF draft exports require a new filename because drafts lack a verified revision for an existing destination.

FilesUP checks LibreOffice and OpenOffice `.~lock.<filename>#` files, Microsoft Office `~$<filename>` owner files and OS write access. These are signals. An editor can open a document after a check or use a different locking scheme. PDF and CAD editors have no assumed lock convention.

When a check fails, preview remains available if the file is readable. Reopen the document after closing the other editor. FilesUP offers confirmed cleanup only for matching local LibreOffice/OpenOffice owners with a lock at least 24 hours old and no detected editor process. Other locks stay in place.

