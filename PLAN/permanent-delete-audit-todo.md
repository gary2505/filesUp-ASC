# FilesUP permanent deletion on Windows

Static audit of P2 and P3. No live deletion or disk measurements. The failures below are visible in source. Identifying which affected a specific deletion requires the operation log and volume evidence.

## What can keep the space occupied

| Path | Finding | Evidence |
|---|---|---|
| Smart Delete off, estimated count ≤100 | The router ignores the permanent flag and requests recycling. A single huge file qualifies regardless of bytes. P3 omits the estimate, so one selected folder counts as one even with millions of children. | [Router](../src/lib/features/delete/delete-router.ts#L43), [P2](../src/lib/P2/parts/deleteWorkflow.ts#L944), [P3](../src/lib/P3/parts/deleteWorkflow.ts#L944) |
| Smart Delete on by default, or count >100 | Each selection starts a Rust job. The router discards its ID. Both panels immediately mark every path deleted with zero failures. A large tree may still be scanning, deleting, or already failed. | [Settings](../src/lib/features/settings/settings.ts#L200), [job startup](../src-tauri/src/transfer/state.rs#L81), [router](../src/lib/features/delete/delete-router.ts#L109) |
| Permanent staging | Renaming into `.filesUp-tmp/del` on the same volume leaves the data allocated. A crash or metadata write failure after rename can strand it. The first path supplies the entire batch's staging drive. Second-resolution names can collide. | [Rename and metadata](../src-tauri/src/transfer/delete_engine.rs#L190), [drive selection](../src/lib/features/delete/delete-router.ts#L134) |
| Purge failure | Rust logs the Win32 error, tries directory cleanup even for a file, discards metadata even if cleanup fails, then emits done. A locked file can remain under the staged name. A missing tomb after successful deletion can also produce a misleading cleanup warning. | [Purge](../src-tauri/src/transfer/delete_engine.rs#L390), [cleanup](../src-tauri/src/transfer/delete_engine.rs#L464), [completion](../src-tauri/src/transfer/delete_engine.rs#L513) |
| Space accounting | Size estimation follows links that deletion treats as leaves. The engine samples caller-available bytes immediately on a drive prefix and labels every negative delta as ReFS overhead without verifying the cause. | [Size and free space](../src-tauri/src/transfer/delete_engine.rs#L99), [delta](../src-tauri/src/transfer/delete_engine.rs#L487) |

## P0 · Diagnose the affected volume before cleanup

- [ ] Correlate the original path and time with router mode, job start, DISK_SPACE_BEFORE, DIRECT_DELETE_FAIL or DIRECT_DELETE_OK, cleanup errors and DISK_SPACE_AFTER. Check for an unfinished job before retrying.
- [ ] Inspect the affected volume's Recycle Bin and `.filesUp-tmp\del` read-only. Match original paths, timestamps, .p items and .meta records. Preserve unmatched items. Never empty the bin or purge the staging root as a diagnostic.
- [ ] Compare FilesUP with Windows using [fsutil volume diskfree](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/fsutil-volume) on the actual volume. Repeat after the job finishes and relevant handles close. If Windows shows recovery and FilesUP does not, investigate stale drive data. If both stay flat, check staged leftovers, open handles and remaining hard links.

## P0 · Fix routing and completion first

1. [ ] Route confirmed permanent requests through UI → CoreBridge → Policy Engine → Rust, independent of size, count and Smart Delete. Reuse [delete_permanent](../src-tauri/src/ops/fs_ops.rs#L1008) and the existing [Win32 helpers](../src-tauri/src/ops/win_delete.rs#L273) for direct deletion in place. Consolidate the separate [clipboard](../src/lib/features/clipboard/clipboard.ts#L655) and [panel clipboard](../src/lib/features/clipboard/clipboard-panel.ts#L641) routes. Return partial failures to callers.
2. [ ] Keep recycling explicit. Remove the [silent permanent fallback](../src-tauri/src/transfer/delete_engine.rs#L264) and [substring check](../src/lib/features/delete/delete-router.ts#L71) that switches an entire mixed batch to permanent. On recycle failure preserve the data and require explicit confirmation before permanent deletion.
3. [ ] Use [DeleteFileW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-deletefilew) for files and [RemoveDirectoryW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-removedirectoryw) for empty directories, children first. Preserve extended paths and reparse-point boundaries. Reject drive roots and protected targets in policy. Avoid shell command strings and recursive fallback after errors or cancellation.
4. [ ] Track one batch with real backend IDs for every child. Await terminal results, aggregate per-path outcomes and preserve Windows error codes and failing paths. Update both panels from confirmed results only. Report partial deletion, cancellation and failure separately. Retain recovery data until staged contents are verified gone.
5. [ ] Wire live cancellation into the actual traversal. The [staged worker](../src-tauri/src/transfer/delete_engine.rs#L377) updates a different flag and its polling thread can outlive the job. The [direct worker](../src-tauri/src/ops/fs_ops.rs#L1063) samples cancellation only before traversal. Stop scheduling new work, join workers and report what remains.

## P1 · Recovery and accurate space reporting

- [ ] For any remaining staging, resolve each volume separately, validate ownership and writability, use unique job directories and durably record intent before rename. On restart reconcile interrupted jobs. Offer review and retry only for verified leftovers. Never infer authorization from a suffix alone.
- [ ] Release FilesUP preview, archive and mapped-file handles when safe. Report external sharing violations without force-closing other processes. Windows can defer deletion until the last handle closes. Other [hard links](https://learn.microsoft.com/en-us/windows/win32/fileio/hard-links-and-junctions) can retain data.
- [ ] Refresh every affected drive after final results. Query [GetDiskFreeSpaceExW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw) on a surviving directory on the correct volume, including mounted volumes. Record caller-available and total free bytes separately. Recheck at bounded intervals and show measured change separately from deletion status. Never promise logical size as freed space.
- [ ] Avoid full link-following size scans before deletion. Keep progress responsive on huge trees. Count actual outcomes and distinguish inaccessible entries from missing ones.

## Release checks

- [ ] Replace the [simulated disk delta test](../src-tauri/src/testing/delete_system_tests.rs#L141) with real end-to-end measurements on disposable, quiet NTFS and ReFS volumes. It currently writes a fixed −0.28 GB log entry and checks for that text.
- [ ] Test both panels, keyboard and menu, Smart Delete on/off, 1/100/101 items, a fully allocated file over 4 GiB, a deep tree with 100,000+ files, duplicate names and multi-volume batches. Compare with Explorer Shift+Delete on equivalent independent fixtures.
- [ ] Record free bytes before creating fixtures, after writing and closing them, and after deletion. For ordinary single-link files require recovery to the pre-create baseline within measured idle-volume noise and documented filesystem overhead. Require no new bin entry, staged data, or orphan job. Verify the UI agrees with Windows.
- [ ] Inject locked files, delete-sharing handles, denied access, long paths, read-only files, hard links, sparse files, junctions, cancellation and app exit mid-job. Require accurate partial results, intact link targets, no silent mode changes and no false success. Check retry after handles close and recovery after restart.
