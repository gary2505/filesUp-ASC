# llog Format Guide
**AI-agent-only.** No explanations. Silent mode only.

## Runtime format

```text
<t_ms>|<component>|<event>|<path>|<note>
```

Short codes only — everywhere. Never long names.

```text
35100|DE|TB|W:\file.txt|T:A7Q
38400|FO|BO|job:42|M:C1P ms=42
```
---

## Naming rules

* component: **2 chars** preferred, max 3. Uppercase.
* event: **2 chars** preferred, max 4. Uppercase.
* codes must stay stable across the repo.

---

## Source call

```ts
llog(component, event, context?, note?)
```

---

## Two types only

| Type | Tag | Lifecycle |
|------|-----|-----------|
| Temporary debug | `T:<id>` | Remove after fix |
| Monitor / audit | `M:<id>` | Keep, commented out by default |

**ID rules:** 3–5 chars, uppercase letters+digits. Same investigation = same ID.

**Note rule:** tag must be the **first token** in `note`.
```ts
llog('DE', 'TB', ctx, 'T:A7Q');       // correct
llog('DE', 'TB', ctx, 'try T:A7Q');   // wrong
```

---

## Block markers

Every llog group must be wrapped:

```ts
/* LLOG-T:<id>:start */   // temporary
/* LLOG-T:<id>:end */

/* LLOG-M:<id>:start */   // monitor (lines inside are commented out)
/* LLOG-M:<id>:end */
```

Markers are source-only — never emitted to `llog.md`.

---

## One-block rule (T: logs)

**Never wrap individual call sites.** Use ONE block per file/scope to define a thin helper. All call sites are plain one-liners.

Wrong:
```ts
/* LLOG-T:A7Q:start */
llog('DE', 'TB', ctx, 'T:A7Q');
/* LLOG-T:A7Q:end */
/* LLOG-T:A7Q:start */
llog('DE', 'BF', ctx, 'T:A7Q');
/* LLOG-T:A7Q:end */
```

Correct:
```ts
/* LLOG-T:A7Q:start */
function logDE(ev: string, n: string) { llog('DE', ev, ctx, `T:A7Q ${n}`); }
/* LLOG-T:A7Q:end */

logDE('TB', 'step=try'); // T:A7Q
logDE('BF', 'e=denied'); // T:A7Q
```

**Call-site rules:**
* One line max — no multi-line log calls
* Trailing `// T:<id>` comment on every call site line

---

## Removing T: logs (2 operations)

1. Delete the ONE `/* LLOG-T:<id>:start */` … `/* LLOG-T:<id>:end */` block.
2. Regex-delete all call sites: find `^.*// T:<id>[^\n]*\n` → replace all with empty.
3. Verify: search `T:<id>` → zero matches.

---

## Monitor toggle rule

Monitor blocks are **commented out by default**. Enable/disable as a block only.

```ts
/* LLOG-M:C1P:start */
// llog('FO', 'ST', { j: jobId }, 'M:C1P');
// llog('FO', 'BO', { ms }, 'M:C1P ms=42');
/* LLOG-M:C1P:end */
```

* enable = uncomment `llog(...)` lines inside the block
* disable = re-comment them
* never remove monitor blocks unless the code path is deleted

## improvmed  version
MONITOR BLOCK TOGGLE RULE (STRICT SPEC)  
  
Scope: this rule ONLY governs whether the llog(...) lines inside a  
LLOG-*:start / LLOG-*:end block are commented or uncommented.  
It says NOTHING about where the block may be placed in the code  
(function body, top level, loop, etc.) and NOTHING about the  
implementation of llog() itself. Do not infer any such constraint.  
  
Example block:  
  
/* LLOG-M:C1P:start */  
// llog('FO', 'ST', { j: jobId }, 'M:C1P');  
// llog('FO', 'BO', { ms }, 'M:C1P ms=42');  
/* LLOG-M:C1P:end */  
  
Definitions:  
- "block" = everything between the matching :start and :end markers,  
  inclusive of the markers themselves.  
- "enabled" state = every llog(...) line inside the block has its  
  leading `//` removed (active code).  
- "disabled" state = every llog(...) line inside the block has a  
  leading `//` (commented out). This is the DEFAULT state.
RouteLLM
Routing to Claude Sonnet 5

Понял суть проблемы: DeepSeek приплёл несуществующее требование («вызов только внутри функции», рассуждения про node не определён), которого в правиле вообще нет. Нужно переписать блок правил так, чтобы такая трактовка была невозможна — явно и однозначно, без места для домыслов.

Вот более строгая и явная версия правила (на английском — так его лучше поймёт любой AI-агент, включая DeepSeek, так как это техническая спецификация):

MONITOR BLOCK TOGGLE RULE (STRICT SPEC)  
  
Scope: this rule ONLY governs whether the llog(...) lines inside a  
LLOG-*:start / LLOG-*:end block are commented or uncommented.  
It says NOTHING about where the block may be placed in the code  
(function body, top level, loop, etc.) and NOTHING about the  
implementation of llog() itself. Do not infer any such constraint.  
  
Example block:  
  
/* LLOG-M:C1P:start */  
// llog('FO', 'ST', { j: jobId }, 'M:C1P');  
// llog('FO', 'BO', { ms }, 'M:C1P ms=42');  
/* LLOG-M:C1P:end */  
  
Definitions:  
- "block" = everything between the matching :start and :end markers,  
  inclusive of the markers themselves.  
- "enabled" state = every llog(...) line inside the block has its  
  leading `//` removed (active code).  
- "disabled" state = every llog(...) line inside the block has a  
  leading `//` (commented out). This is the DEFAULT state.  
  
Allowed operations:  
1. Enable a block  -> uncomment ALL llog(...) lines inside that  
   single start/end pair. Do not touch other blocks.  
2. Disable a block -> re-comment ALL llog(...) lines inside that  
   same block.  
  
Forbidden operations:  
- Never enable/disable only some lines within one block (all-or-  
  nothing per block).  
- Never delete the start/end markers or the llog(...) lines, unless  
  the entire surrounding code path they log is being deleted.  
- Never move, wrap, or relocate the block into a different scope  
  (e.g. wrapping it in a new function) as part of a toggle  
  operation — toggling is a comment-only change, not a refactor.  
- Never change llog() call arguments, format strings, or add/remove  
  parameters as part of a toggle operation.  
  
If asked to "enable/disable monitor block <ID>", the ONLY diff  
allowed is adding/removing `//` on the llog(...) lines between that  
block's start/end markers. Any other code change is out of scope  
for this instruction.
---

## Placement

Add only at meaningful checkpoints: start/finish/error, lock acquire/release, retry, duplicate-run guard. Avoid per-item noise.
* confirm `AD` at the end

---

## 13) PowerShell

```powershell
Get-Content V:\filesUp\.ai\bundles\llog.md -Wait -Tail 20
Get-Content V:\filesUp\.ai\bundles\llog.md
Select-String -Path V:\filesUp\.ai\bundles\llog.md -Pattern "\|RS\||\|DX\||\|PF\|"
$events = Get-Content V:\filesUp\.ai\bundles\llog.md
$events | ForEach-Object { ($_ -split '\|')[2] } | Group-Object | Sort-Object Count -Descending
```

---

## 14) Important Notes

1. `llog.md` is truncated on app restart
2. use `llog.md` for current session only
3. block markers exist only in source code
4. temporary logs are deleted after fix
5. monitor logs stay in code, commented by default
6. all new llog lines must use short names only
