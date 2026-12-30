I'll start by tracing the full chain in the live code (frontend orchestrator → `invokeOp` → Rust → cancel registry) before touching anything.

Trace so far confirms the plan, and adds two facts: GPS cancel only aborts the frontend promise (nothing tells Rust `cancel_operation`), and `safeInvoke.ts:95` sends that command a snake_case key too. Reading the last few pieces (results list, locale keys, template wiring), then implementing.

Cancel registry is rewritten (`cancel.rs`: sticky `CancellationToken`, cancel-before-registration, sync `is_canceled`, tests). Now the search walk itself: per-entry cancel checks, bounded reads, and tests.

Rust side and `invoke-op.ts` are done; the pure scheduler module is written. Adding its Vitest coverage next, then wiring the Svelte component.

Component and Find bar are wired (Enter runs now, IME-safe; both branches cancel on any change; popup close stops the search). Adding the two status messages to the seven locale files now, then a full read-through of everything edited.

- **What:** all 8 items are implemented, using your list unchanged as the spec. [cancel.rs](D:/filesUp/src-tauri/src/cancel.rs) now keeps a cancel sticky and remembers one that lands before registration. [search.rs](D:/filesUp/src-tauri/src/commands/search.rs) checks the cancel before every entry, before each file read and before matching, and caps the read at 1 MB + 1 byte. [invoke-op.ts](D:/filesUp/src/lib/tauri/invoke-op.ts) sends `opId` and now tells Rust `cancel_operation` on every cancel path (manual, GPS timeout, caller signal). The new [search-schedule.ts](D:/filesUp/src/lib/global-search-v1/search-schedule.ts) holds the 500 ms debounce, 3 characters for Text and 2 for names, Enter running immediately, and cancelling both branches on any change. [global-search.svelte](D:/filesUp/src/lib/global-search-v1/global-search.svelte) and `find-bar.svelte` are wired to it, with two new `gs.status.*` keys in all 7 locale files.
- **Why:** two things outside your list were needed for cancel to stop disk work. GPS cancel only aborted the JS promise and never notified Rust. The walks also never yielded their runtime thread, so `cancel_operation` could not run while every worker was inside a walk; the walk now yields every 500 entries. Left alone: `safeInvoke.cancelInvoke` still sends `request_id` (legacy gps-lite path).
- **Result:** nothing is compiled or run, per your no-tests rule. The new Rust tests (`cancel.rs`, `search.rs`) and `search-schedule.test.ts` are written but unexecuted, so item 8's verification is still open; I only parsed the 7 locale files as valid JSON. Say the word and I run `cargo test` and `vitest`.

I have  answer with to do list from Some AI model for my question was What best practice delay  to start search on disc must be (to keep cpu usage  low) when user entering word.
**500 ms after the last keystroke and a 3-character minimum is the right setting for disk text search.** Delay is the smaller lever here, because every search walks the same files whatever the query length; cancel is the bigger one.


`cm-search.ts` is the in-buffer CodeMirror search and needs no change. The disk search is in `global-search.svelte`, which today waits 300 ms, starts from 1 character, and has a cancel that never stops the Rust walk.

## To-do, ordered by CPU saved

1. **Make cancel reach Rust.** invoke-op.ts:60 sends the id as `op_id`, but Tauri only matches the camelCase `opId`. Rust registers its own id, so the cancel targets an unknown one. Renaming the key affects every op that goes through `invokeOp`.
2. **Let the walk see a cancel.** cancel.rs:109 polls a bare `Notify` that `cancel_op` wakes with `notify_waiters`, so a poll after the cancel still returns false. Your own test notes this at search.rs:797. Add an `AtomicBool` to `OpHandle`.
3. **Check cancel before each file read.** search.rs:212 checks every 500 entries, and in text search one entry means up to 1 MB read plus regex. Chunked reads are not needed, because files over 1 MB are skipped.
4. **Cancel on every keystroke.** global-search.svelte:264 only bumps the sequence, so the old search keeps reading through the whole debounce window until the next one starts.
5. **Cancel both searches.** `activeSearch` holds one call (global-search.svelte:304, line 331). With Text and File both on, cancel stops the name search and the text search keeps going.
6. **Raise the debounce from 300 to 500 ms.** The constant is at global-search.svelte:63. Leave Quick mode alone, because largest/recent don't depend on the query.
7. **Add a minimum length: 3 characters for Text, 2 for File/Folder.** Name search reads no file contents, so it can start earlier. Gate it in the effect at global-search.svelte:254 and show a "type more or press Enter" status, with a new `gs.status.*` key in all 7 language files.
8. **Run immediately on Enter.** find-bar.svelte:145 handles only ↑/↓. Add `Enter` to start the search at once, ignoring the delay and the minimum.

Already in place: clearing the field cancels and resets results (global-search.svelte:254).


Goal: Improve it. Than
run it against the first-principles → steelman → red-team pass and end as prompt on English with the only  list errors and improvements  for next AI agent.

***
What best practice delay  to start search on disc must be (to keep cpu usage  low) when user entering word.

Для поиска по диску в FractalApp я бы начал с **задержки 500 мс после последнего нажатия и автопоиска от 3 символов**. 

| Действие пользователя | Поведение |
|---|---|
| Ввёл 1–2 символа | Показать подсказку «Введите ещё символы или нажмите Enter». |
| Ввёл 3+ символа | Запустить поиск через **500 мс** после последнего изменения запроса. Каждый новый символ сбрасывает таймер. |
| Нажал Enter | Запустить поиск сразу, даже для короткого запроса. |
| Изменил запрос во время поиска | Отменить предыдущий поиск в Rust и запустить новый после паузы. |
| Очистил поле | Отменить поиск и очистить результаты. |

Для снижения нагрузки **отмена обхода важнее разницы между 500 и 700 мс**. Если интерфейс только скрывает устаревшие результаты, Rust продолжает читать диск. Держите один активный обход для панели поиска и проверяйте отмену между файлами и порциями чтения больших файлов.
Для очень больших папок можно оставить запуск по Enter.