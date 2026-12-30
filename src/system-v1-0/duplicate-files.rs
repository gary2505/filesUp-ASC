use crate::{
    cancel::OpHandle,
    cleanup_files::{local_path, walk_files, Candidate},
    recycle_copy::RecycleApartment,
    windows_scan::{check_cancel, run},
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{hash_map::RandomState, HashMap, HashSet, VecDeque},
    ffi::OsStr,
    fs::File,
    hash::{BuildHasher, Hasher},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::ipc::Channel;

const CHUNK: usize = 128 * 1024;
const SAMPLE: usize = 64;
const SNAPSHOT_LIMIT: usize = 8;
static SNAPSHOTS: Mutex<VecDeque<Snapshot>> = Mutex::new(VecDeque::new());

struct Snapshot {
    id: String,
    groups: Vec<Vec<Candidate>>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateProgress {
    stage: &'static str,
    files: u64,
    skipped: u64,
}

#[derive(Serialize)]
struct DuplicateCopy {
    path: String,
    folder: String,
}

#[derive(Serialize)]
struct DuplicateGroup {
    name: String,
    bytes: u64,
    copies: Vec<DuplicateCopy>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateScan {
    scan_id: String,
    groups: Vec<DuplicateGroup>,
    files: u64,
    skipped: u64,
}

#[derive(Serialize)]
pub struct DuplicateSummary {
    groups: usize,
    files: u64,
    skipped: u64,
}

#[derive(Deserialize)]
pub struct RecycleSelection {
    group: usize,
    keep: usize,
    remove: Vec<usize>,
}

#[derive(Serialize)]
struct SkippedCopy {
    path: String,
    reason: String,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleResult {
    moved: usize,
    bytes: u64,
    skipped: Vec<SkippedCopy>,
}

fn display(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

fn in_recycle_bin(path: &Path) -> bool {
    path.components().nth(2).is_some_and(|component| {
        let name = component.as_os_str();
        name.eq_ignore_ascii_case(OsStr::new("$Recycle.Bin"))
            || name.eq_ignore_ascii_case(OsStr::new("RECYCLER"))
    })
}

#[tauri::command]
pub fn duplicate_scan_folders() -> Vec<String> {
    let folders = [
        dirs::download_dir(),
        dirs::document_dir(),
        dirs::picture_dir(),
    ]
    .into_iter()
    .flatten()
    .map(|path| display(&path))
    .collect();
    let (roots, _) = scan_roots(folders);
    roots.iter().map(|path| display(path)).collect()
}

fn scan_roots(folders: Vec<String>) -> (Vec<PathBuf>, u64) {
    let mut skipped = 0;
    let mut roots = Vec::new();
    for raw in folders {
        match local_path(Path::new(&raw)) {
            Ok(path) if path.is_dir() && !in_recycle_bin(&path) => roots.push(path),
            _ => skipped += 1,
        }
    }
    roots.sort_unstable();
    let mut distinct: Vec<PathBuf> = Vec::new();
    for path in roots {
        if !distinct.iter().any(|root| path.starts_with(root)) {
            distinct.push(path);
        }
    }
    (distinct, skipped)
}

fn quick_sample(file: &mut File, bytes: u64, index: &RandomState) -> std::io::Result<u64> {
    let mut digest = index.build_hasher();
    let mut buffer = [0; SAMPLE];
    let sample = bytes.min(SAMPLE as u64);
    let remainder = bytes - sample;
    for offset in [0, remainder / 2, remainder] {
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut buffer[..sample as usize])?;
        digest.write(&buffer[..sample as usize]);
        if remainder == 0 {
            break;
        }
    }
    Ok(digest.finish())
}

fn fingerprint(
    candidate: &Candidate,
    index: &RandomState,
    buffer: &mut [u8],
    handle: &OpHandle,
) -> Result<u64, String> {
    let mut file = candidate
        .compared_file(false)
        .map_err(|error| error.to_string())?;
    let mut digest = index.build_hasher();
    let mut remaining = candidate.bytes();
    while remaining > 0 {
        check_cancel(handle)?;
        let count = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..count])
            .map_err(|error| error.to_string())?;
        digest.write(&buffer[..count]);
        remaining -= count as u64;
    }
    Ok(digest.finish())
}

fn identical(
    left: &mut File,
    right: &mut File,
    bytes: u64,
    buffers: &mut [Vec<u8>; 2],
    handle: &OpHandle,
) -> Result<bool, String> {
    left.rewind().map_err(|error| error.to_string())?;
    right.rewind().map_err(|error| error.to_string())?;
    let [a, b] = buffers;
    let mut remaining = bytes;
    while remaining > 0 {
        check_cancel(handle)?;
        let count = remaining.min(CHUNK as u64) as usize;
        left.read_exact(&mut a[..count])
            .map_err(|error| error.to_string())?;
        right
            .read_exact(&mut b[..count])
            .map_err(|error| error.to_string())?;
        if a[..count] != b[..count] {
            return Ok(false);
        }
        remaining -= count as u64;
    }
    Ok(true)
}

fn confirm_matches(
    candidates: Vec<Candidate>,
    buffers: &mut [Vec<u8>; 2],
    handle: &OpHandle,
    skipped: &mut u64,
) -> Result<Vec<Vec<Candidate>>, String> {
    let mut groups: Vec<Vec<Candidate>> = Vec::new();
    'copies: for candidate in candidates {
        check_cancel(handle)?;
        let Ok(mut file) = candidate.compared_file(false) else {
            *skipped += 1;
            continue;
        };
        for group in &mut groups {
            let Ok(mut keeper) = group[0].compared_file(false) else {
                continue;
            };
            match identical(&mut file, &mut keeper, candidate.bytes(), buffers, handle) {
                Ok(true) => {
                    group.push(candidate);
                    continue 'copies;
                }
                Ok(false) => {}
                Err(_) => {
                    check_cancel(handle)?;
                    *skipped += 1;
                    continue 'copies;
                }
            }
        }
        groups.push(vec![candidate]);
    }
    groups.retain(|group| group.len() > 1);
    Ok(groups)
}

fn scan(
    roots: &[PathBuf],
    handle: &OpHandle,
    mut report: impl FnMut(DuplicateProgress),
) -> Result<(Vec<Vec<Candidate>>, DuplicateProgress), String> {
    let mut counts = DuplicateProgress {
        stage: "listing",
        files: 0,
        skipped: 0,
    };
    let mut last_update = Instant::now();
    let mut sizes: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for root in roots {
        walk_files(
            root,
            handle,
            |entry| in_recycle_bin(entry.path()),
            |entry| {
                match entry {
                    Ok((file, metadata)) if file.path().to_str().is_some() => {
                        counts.files += 1;
                        sizes
                            .entry(metadata.len())
                            .or_default()
                            .push(file.into_path());
                    }
                    _ => counts.skipped += 1,
                }
                if last_update.elapsed() >= Duration::from_millis(280) {
                    report(counts);
                    last_update = Instant::now();
                }
            },
        )?;
    }
    counts.stage = "comparing";
    report(counts);
    let index = RandomState::new();
    let mut buffers = [vec![0; CHUNK], vec![0; CHUNK]];
    let mut groups = Vec::new();
    for (size, paths) in sizes.into_iter().filter(|(_, paths)| paths.len() > 1) {
        let mut sampled: HashMap<u64, Vec<Candidate>> = HashMap::new();
        for path in paths {
            check_cancel(handle)?;
            let Ok((mut file, candidate)) = Candidate::open_for_scan(path) else {
                counts.skipped += 1;
                continue;
            };
            if candidate.bytes() != size {
                counts.skipped += 1;
                continue;
            }
            match quick_sample(&mut file, size, &index) {
                Ok(key) => sampled.entry(key).or_default().push(candidate),
                Err(_) => counts.skipped += 1,
            }
        }
        for candidates in sampled.into_values().filter(|group| group.len() > 1) {
            if candidates.len() <= 2 {
                groups.extend(confirm_matches(
                    candidates,
                    &mut buffers,
                    handle,
                    &mut counts.skipped,
                )?);
                continue;
            }
            let mut fingerprints: HashMap<u64, Vec<Candidate>> = HashMap::new();
            for candidate in candidates {
                match fingerprint(&candidate, &index, &mut buffers[0], handle) {
                    Ok(key) => fingerprints.entry(key).or_default().push(candidate),
                    Err(_) => {
                        check_cancel(handle)?;
                        counts.skipped += 1;
                    }
                }
            }
            // Fingerprints are only a filter. Matching candidates are compared byte for byte.
            for group in fingerprints.into_values().filter(|group| group.len() > 1) {
                groups.extend(confirm_matches(
                    group,
                    &mut buffers,
                    handle,
                    &mut counts.skipped,
                )?);
            }
        }
    }
    for group in &mut groups {
        group.sort_unstable_by(|left, right| left.path().cmp(right.path()));
    }
    groups.sort_unstable_by_key(|group| {
        (
            Reverse(group[0].bytes().saturating_mul((group.len() - 1) as u64)),
            group[0].path().to_path_buf(),
        )
    });
    Ok((groups, counts))
}

#[tauri::command]
pub async fn scan_duplicate_files(
    folders: Vec<String>,
    op_id: String,
    on_progress: Channel<DuplicateProgress>,
) -> Result<DuplicateScan, String> {
    run(op_id, move |id, handle| {
        let (roots, skipped) = scan_roots(folders);
        if roots.is_empty() {
            return Err("Choose at least one readable folder on a local drive.".into());
        }
        let (groups, counts) = scan(&roots, handle, |progress| {
            let _ = on_progress.send(progress);
        })?;
        let rows = groups
            .iter()
            .map(|group| DuplicateGroup {
                name: group[0]
                    .path()
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                bytes: group[0].bytes(),
                copies: group
                    .iter()
                    .map(|copy| DuplicateCopy {
                        path: display(copy.path()),
                        folder: display(copy.path().parent().unwrap_or(copy.path())),
                    })
                    .collect(),
            })
            .collect();
        check_cancel(handle)?;
        let mut snapshots = SNAPSHOTS.lock().map_err(|error| error.to_string())?;
        if snapshots.len() >= SNAPSHOT_LIMIT {
            snapshots.pop_front();
        }
        snapshots.push_back(Snapshot {
            id: id.into(),
            groups,
        });
        Ok(DuplicateScan {
            scan_id: id.into(),
            groups: rows,
            files: counts.files,
            skipped: counts.skipped + skipped,
        })
    })
    .await
}

#[tauri::command]
pub async fn scan_duplicate_summary(
    op_id: String,
    on_progress: Channel<DuplicateProgress>,
) -> Result<DuplicateSummary, String> {
    run(op_id, move |_, handle| {
        let (roots, skipped) = scan_roots(duplicate_scan_folders());
        if roots.is_empty() {
            return Err("No readable Downloads, Documents, or Pictures folders were found.".into());
        }
        let (groups, counts) = scan(&roots, handle, |progress| {
            let _ = on_progress.send(progress);
        })?;
        check_cancel(handle)?;
        Ok(DuplicateSummary {
            groups: groups.len(),
            files: counts.files,
            skipped: skipped + counts.skipped,
        })
    })
    .await
}

fn validate(snapshot: &Snapshot, selections: &[RecycleSelection]) -> Result<(), String> {
    let mut seen = HashSet::new();
    if selections.is_empty() {
        return Err("Select at least one copy to recycle.".into());
    }
    for selection in selections {
        let group = snapshot
            .groups
            .get(selection.group)
            .ok_or("Scan again to refresh the duplicate groups.")?;
        if selection.keep >= group.len()
            || !seen.insert(selection.group)
            || selection.remove.is_empty()
        {
            return Err("Choose one copy to keep in each selected group.".into());
        }
        let mut copies = HashSet::new();
        if selection
            .remove
            .iter()
            .any(|copy| *copy == selection.keep || *copy >= group.len() || !copies.insert(*copy))
        {
            return Err("The copy marked Keep must stay in its original location.".into());
        }
    }
    Ok(())
}

fn verify_and_recycle(
    keeper: &Candidate,
    keep_file: &mut File,
    copy: &Candidate,
    shell: &RecycleApartment,
    buffers: &mut [Vec<u8>; 2],
    handle: &OpHandle,
) -> Result<(), String> {
    // Deny writers while comparing. The keeper also denies delete access for the
    // group; only the selected copy shares delete access with the Windows shell.
    let mut copy_file = copy
        .compared_file(true)
        .map_err(|error| error.to_string())?;
    if !identical(keep_file, &mut copy_file, copy.bytes(), buffers, handle)? {
        return Err("The copies no longer have identical contents.".into());
    }
    keeper
        .verify_path(keep_file)
        .map_err(|error| error.to_string())?;
    copy.verify_path(&copy_file)
        .map_err(|error| error.to_string())?;
    check_cancel(handle)?;
    shell.recycle(copy.path())
}

fn recycle(
    snapshot: Snapshot,
    selections: Vec<RecycleSelection>,
    handle: &OpHandle,
    result: &mut RecycleResult,
) -> Result<(), String> {
    let shell = RecycleApartment::open().map_err(|error| error.to_string())?;
    let mut buffers = [vec![0; CHUNK], vec![0; CHUNK]];
    for selection in selections {
        check_cancel(handle)?;
        let group = &snapshot.groups[selection.group];
        let keeper = &group[selection.keep];
        let mut keeper_file = keeper.compared_file(false);
        for index in selection.remove {
            check_cancel(handle)?;
            let copy = &group[index];
            let moved = match keeper_file.as_mut() {
                Ok(file) => verify_and_recycle(keeper, file, copy, &shell, &mut buffers, handle),
                Err(_) => Err("The copy marked Keep is missing, locked, or changed.".into()),
            };
            match moved {
                Ok(()) => {
                    result.moved += 1;
                    result.bytes = result.bytes.saturating_add(copy.bytes());
                }
                Err(reason) => result.skipped.push(SkippedCopy {
                    path: display(copy.path()),
                    reason,
                }),
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn recycle_duplicate_copies(
    scan_id: String,
    selections: Vec<RecycleSelection>,
    op_id: String,
) -> Result<RecycleResult, String> {
    run(op_id, move |_, handle| {
        let snapshot = {
            let mut snapshots = SNAPSHOTS.lock().map_err(|error| error.to_string())?;
            let index = snapshots
                .iter()
                .position(|snapshot| snapshot.id == scan_id)
                .ok_or("Scan again to review the current copies.")?;
            validate(&snapshots[index], &selections)?;
            snapshots.remove(index).expect("validated duplicate scan")
        };
        let mut result = RecycleResult::default();
        let finished = recycle(snapshot, selections, handle, &mut result);
        crate::recent_changes::record_cleanup(
            crate::recent_changes::ChangeKind::Recycled,
            "Duplicate copies moved to Recycle Bin",
            result.bytes,
            result.moved as u64,
            result.skipped.len() as u64,
        );
        finished.map(|()| result)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::{cleanup_op, register_op};
    use std::fs;

    #[test]
    fn scans_identical_contents_across_overlapping_folders() {
        let temporary = tempfile::tempdir().unwrap();
        let root = local_path(temporary.path()).unwrap();
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        let identical = vec![b'a'; 4096];
        let mut different = identical.clone();
        different[100] = b'b';
        fs::write(root.join("original.bin"), &identical).unwrap();
        fs::write(nested.join("renamed.bin"), &identical).unwrap();
        fs::write(root.join("different.bin"), different).unwrap();
        let linked = root.join("linked.bin");
        fs::write(&linked, b"other file").unwrap();
        fs::hard_link(linked, nested.join("hard-link.bin")).unwrap();
        let (roots, skipped) = scan_roots(vec![display(&nested), display(&root)]);
        assert_eq!((roots.len(), skipped), (1, 0));

        let id = "duplicate-files-content-test";
        let (groups, counts) = scan(&roots, &register_op(id), |_| {}).unwrap();
        cleanup_op(id);
        assert_eq!((counts.files, counts.skipped), (5, 2));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 2);
        let names: Vec<_> = groups[0]
            .iter()
            .map(|copy| copy.path().file_name().unwrap().to_str().unwrap())
            .collect();
        assert!(names.contains(&"original.bin"));
        assert!(names.contains(&"renamed.bin"));
    }

    #[test]
    #[ignore = "uses the Windows Recycle Bin for a temporary test file"]
    fn recycles_only_verified_copies_and_preserves_the_keeper() {
        let temporary = tempfile::tempdir().unwrap();
        let root = local_path(temporary.path()).unwrap();
        let paths: Vec<_> = ["keep.txt", "copy.txt", "changed.txt"]
            .map(|name| root.join(name))
            .into();
        for path in &paths {
            fs::write(path, b"same contents").unwrap();
        }
        let group = paths
            .iter()
            .map(|path| Candidate::open_for_scan(path.clone()).unwrap().1)
            .collect();
        let snapshot = Snapshot {
            id: String::new(),
            groups: vec![group],
        };
        assert!(validate(
            &snapshot,
            &[RecycleSelection {
                group: 0,
                keep: 0,
                remove: vec![0]
            }]
        )
        .is_err());
        fs::write(&paths[2], b"changed contents").unwrap();
        let selection = vec![RecycleSelection {
            group: 0,
            keep: 0,
            remove: vec![1, 2],
        }];
        validate(&snapshot, &selection).unwrap();
        let id = "duplicate-files-recycle-test";
        let mut result = RecycleResult::default();
        recycle(snapshot, selection, &register_op(id), &mut result).unwrap();
        cleanup_op(id);
        assert_eq!(
            result.moved,
            1,
            "{:?}",
            result
                .skipped
                .iter()
                .map(|copy| &copy.reason)
                .collect::<Vec<_>>()
        );
        assert_eq!(result.bytes, 13);
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(fs::read(&paths[0]).unwrap(), b"same contents");
        assert_eq!(fs::read(&paths[2]).unwrap(), b"changed contents");
        assert!(!paths[1].exists());
        let original = PathBuf::from(display(&paths[1]));
        let item = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .find(|item| item.original_path() == original)
            .expect("test copy in Recycle Bin");
        trash::os_limited::restore_all([item]).unwrap();
        assert_eq!(fs::read(&paths[1]).unwrap(), b"same contents");
    }
}
