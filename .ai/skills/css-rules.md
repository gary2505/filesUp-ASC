---
description: Use DaisyUI components and Tailwind utilities while inheriting root font settings.
---

# CSS rules

- Use DaisyUI components and Tailwind utility classes for styling. No new component CSS overrides; shared utilities live in `src/app.css`.
- The CSS examples below describe existing shared utilities, not permission to add overrides or explicit typography to new elements. Root font inheritance remains the default.
- Font must inherit from `:root`:

  ```css

  :root {
    font-family: var(--font-sans);
    --font-size-root: 14px;
    font-size: var(--font-size-root);
  }
  ```

- Do not apply explicit font sizes or font families, including `text-xs`, `text-sm`, `text-app-sm`, or `text-app-md`, to new or corrected elements. Let them inherit the root cascade. Existing typography utilities are legacy, not the default for new work.
- DaisyUI controls set their own font sizes: `btn` defaults to `0.875rem`, and `btn-sm` sets `0.75rem`. Removing `text-*` alone does not restore inheritance. Use the Tailwind utility `[font-size:inherit]` on a control when needed; it restores inheritance without hardcoding a size. Size modifiers may remain for control dimensions.
- CRITICAL for future agents: the P2 delete confirmation was reduced to 75% of the root font by `text-app-sm` and `btn-sm`. Keep its filename and action labels at the inherited root size and verify they follow user font settings. Do not change global `--size-*` tokens to fix an isolated popup.
- Check rendered font sizes, including DaisyUI controls, at the default root size and a larger user setting. A value in `rem` scales with the root but does not mean the element inherits its size.

/*─── Logical font-size utilities ───────────────────────────────────────────  
   Legacy definitions from app.css; do not add these to enforce inheritance.
   Values come from :root variables → user can override via settings.  
   ────────────────────────────────────────────────────────────────────────*/  
.text-app-sm { font-size: var(--size-sm); }  
.text-app-md { font-size: var(--size-md); }  
.text-app-lg { font-size: var(--size-lg); }  
.text-app-xl { font-size: var(--size-xl); }

/*─── Logical icon-size utilities ───────────────────────────────────────────  
   Use these classes on SVG elements for consistent icon sizing.  
   Values are fixed px (not relative to root font size).  
   ──────────────────────────────────────────────────────────────────────────*/  
.icon-app-sm { width: 12px; height: 12px; }  
.icon-app-md { width: 14px; height: 14px; }  
.icon-app-lg { width: 18px; height: 18px; }

/*─── Icon button base style ─────────────────────────────────────────────  
       Use on `<button>` wrappers, then place `<svg class="icon-app-base">` or  Unicode text inside.  
   ──────────────────────────────────────────────────────────────────────*/  
.icon-app-base {  
  width: 24px;  
  height: 24px;  
  display: flex;  
  align-items: center;  
  justify-content: center;  
  border: 0;  
  color: inherit;  
  background: transparent;  
  cursor: pointer;  
  border-radius: 4px;  
  opacity: 0.7;  
}  
.icon-app-base:hover {  
  background: oklch(0 0 0 / 0.1);  
  opacity: 1;  
}

/*─── App button base — used on all buttons across the app ─────────────*/
.btn-app {
  cursor: pointer !important;
  border: 0;
  background: transparent;
  color: inherit;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.btn-app:hover {
  background: oklch(0 0 0 / 0.1);
}
.btn-app:active {
  background: oklch(0 0 0 / 0.15);
}
