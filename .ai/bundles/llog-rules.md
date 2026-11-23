# Llogging

- Canonical files:
  - `.ai/bundles/llog.md`
- See `Agent-llog-format-guide.md` for full format spec.
- `llog` format:
  - `<t_ms>|<component>|<event>|<path>|<note>`
- Use short, stable uppercase codes.
- Log meaningful checkpoints only: start / finish / fail / lock / retry / guard.
- Temporary logs use event prefix `T` + 3 uppercase chars (e.g. `TMPB`, `TAGN`, `TID1`). Place actual id/description in `note` field.
- Regex cleanup: search `llog\(.*,\s*'T[A-Z]{3}'` to find all temp log call sites.
- Monitor logs use event prefix `M` + 3 uppercase chars (e.g. `MPRF`, `MDBG`). Stay commented out by default: `// llog('CMP', 'MPRF', ...)`.
- Frontend call: `llog(component, event, context?, note?)`
- Rust call: `debug_bundle::log_event(component, event, context?, note?)`
- Follow helper-block + one-line call-site pattern.
- Regex-delete temp log lines: search and remove lines matching the temp regex.

## Rust validation (backend enforces)

| Field     | Max chars | Allowed chars              |
|-----------|-----------|----------------------------|
| component | 3         | `[A-Z]` only               |
| event     | 4         | `[A-Z]` only               |
| path/note | unlimited | sanitized (no `\n\r\|`)    |

Failing validation returns `LLOG_BAD_COMPONENT` / `LLOG_BAD_EVENT` error — component is silently dropped. No colons, dashes, or lowercase allowed in component/event codes.
