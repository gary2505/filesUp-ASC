📝 RESPONSE RULES:
• No summary reports, 3-line report only (what/why/result)
• Concise answers
• Use memory, not re-read

⚙️ CODE RULES:
• Reuse existing patterns
• No duplicate code
• Use Svelte runes ($state/$derived/$effect)
• No Tauri plugins
• Use DaisyUI
• Follow existing conventions
* UI → CoreBridge → Policy Engine → Rust; never bypass.
* Reuse existing templates (`src/lib/ui/tpl/`), helpers and infrastructure ).
* For feature UI, follow this order:
  1. **Example** — Find the verified example in `src/lib/ui/examples/registry.ts` and copy how it uses the template.
  2. **Contract** — Check `src/lib/ui/tpl/<name>.contract.md` for public API details the example omits.
  3. **Source** — Read `src/lib/ui/tpl/<name>.svelte` only if the example and contract leave a question unanswered. Keep drag, focus, and Bits UI logic in the o  

🏗️ ARCHITECTURE and UI:
* Stack: Tauri 2, Rust, Svelte 5 with runes , TypeScript, DaisyUI. New components need \$props/\$derived/\$effect.
• FilesUP file manager app
• Panel-based UI (P0/P1/P2/P3/P4), tab bar, nav bar, status bar
* UI → CoreBridge → Policy Engine → Rust; never bypass. Reuse existing templates (src/lib/ui/tpl/), helpers, and infrastructure. Lowercase kebab-case names, max \~500-700 lines per new file
  1. Example: verified usage in src/lib/ui/examples/registry.ts.
  2. Contract: src/lib/ui/tpl/<name>.contract.md for missing API details.
  3. Source: src/lib/ui/tpl/<name>.svelte only if needed. Keep drag, focus, and Bits UI behavior in the template.
- Respect stable IDs and the existing ID registry; never invent structural IDs. Use shared path/logging helpers. Localize user-visible text in en/ru/zh/ja/es.

Use **`Search label:`** as the comment prefix. It tells the agent to copy the exact English UI wording.

### Rules for the AI agent

1. Prefer descriptive i18n keys such as `common.close` or `search.clearSearch` for new controls.
2. If the exact English wording isn’t searchable at the point of use, add a `Search label:` comment immediately above the control. Keep existing translation keys.
3. Copy the exact English text from the default locale. For icon-only buttons, use the tooltip or accessible label. If they differ, include both.
4. Update the comment whenever the English wording changes. Keep all displayed text and accessibility labels wired to i18n.
```svelte
<!-- Search label: Clear search -->
<button title={t('search.action_02')} aria-label={t('search.action_02')}>
  <XIcon />
</button>
```

For an × that dismisses a dialog, use `<!-- Search label: Close -->`. For an × that empties the search field, use `<!-- Search label: Clear search -->`.

Comments worth preserving
- Use // 🔍 SEARCH: to identify important logic or useful code-search entry points; use // CRITICAL for next agent: for non-obvious invariants. Follow the file's valid comment syntax.
* The app is built from versioned blocks. Every feature/panel/subproject is its own unit named \<name>-v\<major>-\<minor>: folders like src/editor/editor-v1-0/, src/code-map/code-map-v1-1/, src/tauriDB/tauridb-v1-1/, src/ai-tools/ai-tools-v1-0/; panel files like src/main-window/main-v1-4.svelte, src/p4/p4-v1-1.svelte. Stable core owns version loading and rollback; work advances in small verified blocks; only one version of a block is active at a time.
 
• Current work: src\lib\office-v1-2 
 previous work: P2 refactoring (extract from 5448-line FolderTreePanel)



```


