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
  3. **Source** — Read `src/lib/ui/tpl/<name>.svelte` only if the example and contract leave a question unanswered. Keep drag, focus, and Bits UI logic in the o  \

🏗️ ARCHITECTURE:
• Tauri 2 + Svelte 5 with runes, TypeScript, DaisyUI; pnpm/Vitest.
• FilesUP file manager app
• Panel-based UI (P0/P1/P2/P3/P4)
 
• Current work: src\lib\office-v1-2 
 previous work: P2 refactoring (extract from 5448-line FolderTreePanel)



```


