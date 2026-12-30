// src/lib/global-search-v1/system-folders.ts
// The Exclude row's System folders icon: known Windows system folders, matched by FULL
// path so a project folder named Windows never triggers the icon. Mirrors
// SYSTEM_FOLDER_NAMES in src-tauri/src/commands/search.rs — keep both in step.

/** Known system-folder names, honored only DIRECTLY under a drive root. */
const SYSTEM_FOLDER_NAMES = [
  'Windows',
  'Program Files',
  'Program Files (x86)',
  'ProgramData',
  '$Recycle.Bin',
  'System Volume Information'
];

/** How the search root relates to the known system folders:
 *  - `'contains'` — a drive root (every drive holds $Recycle.Bin and System Volume
 *    Information): the icon shows On and locked, the walker prunes them.
 *  - `'inside'` — the root IS a known system folder or lives inside one ("C:\Windows"
 *    picked directly): the icon shows Off and locked, the walker stands down and
 *    searches the readable parts with the current Windows permissions.
 *  - `null` — neither (a project folder named Windows does not count). */
export function systemFolderRelation(root: string): 'contains' | 'inside' | null {
  // Windows paths arrive as typed (backslashes); forward slashes are tolerated.
  const parts = root.replace(/\//g, '\\').split('\\').filter(Boolean);
  if (parts.length === 0) return null;
  // A drive root ("C:") contains the system folders of its drive.
  if (parts.length === 1) return /^[a-zA-Z]:$/.test(parts[0]) ? 'contains' : null;
  // Otherwise the first folder decides: "C:\Windows\System32" is inside one,
  // "C:\projects\Windows" is a project folder and is not.
  const first = parts[1].toLowerCase();
  return SYSTEM_FOLDER_NAMES.some((s) => s.toLowerCase() === first) ? 'inside' : null;
}
