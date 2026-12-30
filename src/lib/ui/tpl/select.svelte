<script lang="ts">
  import { tick } from 'svelte';
  import { Select as SelectPrimitive } from 'bits-ui';
  import Scrollbar from './scrollbar.svelte';

  type Option = { value: string; label: string; disabled?: boolean; icon?: string };
  type Props = {
    id: string;
    items: readonly Option[];
    value?: string;
    open?: boolean;
    ariaLabel: string;
    placeholder?: string;
    disabled?: boolean;
    borderWidth?: number;
    size?: 'sm' | 'md';
    class?: string;
    layer?: number;
    onchange?: (value: string) => void | boolean | Promise<void | boolean>;
  };
  let {
    id, items, value = $bindable(''), open = $bindable(false), ariaLabel,
    placeholder = '', disabled = false, borderWidth = 1, size = 'md', class: className = '', layer, onchange
  }: Props = $props();
  let controlValue = $state('');
  let changeNumber = 0;
  $effect.pre(() => { controlValue = value; });
  $effect.pre(() => { if (disabled) open = false; });
  const label = $derived(items.find(item => item.value === value)?.label ?? placeholder);
  // 🔍 SEARCH: "select selected icon" - trigger shows the selected item's icon when supplied
  const selectedIcon = $derived(items.find(item => item.value === value)?.icon);
  const optionId = (option: string) => `${id}-option-${Array.from(option).map(char => char.codePointAt(0)!.toString(16)).join('-') || 'empty'}`;
  async function choose(next: string): Promise<void> {
    const change = ++changeNumber;
    const previous = value;
    value = next;
    try {
      if (await onchange?.(next) === false && change === changeNumber && value === next) value = previous;
    } catch { if (change === changeNumber && value === next) value = previous; }
    finally { if (change === changeNumber) controlValue = value; }
  }
  function reveal(option: string): void {
    void tick().then(() => requestAnimationFrame(() => {
      if (open) document.getElementById(optionId(option))?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }));
  }
</script>

<!-- CRITICAL for future agents: keep the 1px DaisyUI border with lighter base-content contrast in data-theme=dark, the focus accent, and the shared Scrollbar. Highlighting explicitly reveals keyboard selections without Bits' scrollbar-hiding Viewport. Keep the chevron on a shared fixed icon-size utility so user font changes do not resize it. -->
<!-- CRITICAL for future agents: size=sm is an explicit local typography opt-in;
     apply it to the portalled options too and preserve default inheritance. -->
<SelectPrimitive.Root type="single" bind:value={controlValue} bind:open {disabled} items={[...items]} allowDeselect={false} loop
  onValueChange={choose}>
  <div {id} class="min-w-0 {className}">
    <SelectPrimitive.Trigger id={`${id}-trigger`} aria-label={ariaLabel}
      class="flex {size === 'sm' ? 'h-8 gap-1 text-xs' : 'h-10 gap-3'} w-full min-w-0 items-center justify-between rounded-md border border-base-300 [[data-theme=dark]_&]:border-base-content/35 [[data-theme=dark]_&]:focus-visible:border-primary bg-base-100 px-3 text-left text-base-content outline-none focus-visible:border-primary disabled:cursor-not-allowed disabled:opacity-60"
      style={`border-width: ${Math.max(0, borderWidth)}px;`}>
      {#if selectedIcon}
        <!-- CRITICAL for future agents: item icons are filled outline paths (IconService style), so fill, not stroke. -->
        <svg id={`${id}-icon`} class="icon-app-md shrink-0" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path id={`${id}-icon-path`} d={selectedIcon} /></svg>
      {/if}
      <span id={`${id}-label`} class="min-w-0 flex-1 truncate">{label}</span>
      <svg id={`${id}-chevron`} class="icon-app-md shrink-0" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path id={`${id}-chevron-path`} d="m6 9 6 6 6-6" /></svg>
    </SelectPrimitive.Trigger>
  </div>
  <!-- CRITICAL for future agents: the zoom chevron uses borderWidth=0 inside an existing field border. Keep the dropdown list’s own 1px theme border visible. -->
  <SelectPrimitive.Portal>
    <SelectPrimitive.Content id={`${id}-listbox`} sideOffset={4} align="start" collisionPadding={8}
      class="{size === 'sm' ? 'text-xs' : ''} z-50 min-w-[var(--bits-select-anchor-width)] rounded-md border border-base-300 [[data-theme=dark]_&]:border-base-content/35 bg-base-100 p-1 text-base-content shadow-lg outline-none"
      style={layer === undefined ? undefined : `z-index: ${layer};`}
      onEscapeKeydown={(event) => { event.preventDefault(); event.stopPropagation(); open = false; }}
      onInteractOutside={(event) => { if (event.button === 0 || event.button === 2) open = false; }}
      oncontextmenu={(event) => { event.preventDefault(); event.stopPropagation(); open = false; }}>
      {#snippet child({ props, wrapperProps })}
        <div {...wrapperProps} id={`${id}-positioner`} data-popup-portal-root>
          <div {...props}>
            <Scrollbar id={`${id}-scrollbar`} ariaLabel={ariaLabel} class="max-h-[min(20rem,var(--bits-select-content-available-height,20rem))]">
              {#each items as item (item.value)}
                <SelectPrimitive.Item id={optionId(item.value)} value={item.value} label={item.label} disabled={item.disabled}
                  onHighlight={() => reveal(item.value)}
                  class="flex cursor-default select-none items-center rounded px-3 py-2 outline-none data-[highlighted]:bg-base-200 data-[selected]:font-semibold data-[disabled]:pointer-events-none data-[disabled]:opacity-50">
                  {#if item.icon}
                    <svg id={`${optionId(item.value)}-icon`} class="icon-app-md shrink-0 {size === 'sm' ? '' : 'mr-2'}" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path id={`${optionId(item.value)}-icon-path`} d={item.icon} /></svg>
                  {/if}
                  <span id={`${optionId(item.value)}-label`}>{item.label}</span>
                </SelectPrimitive.Item>
              {/each}
            </Scrollbar>
          </div>
        </div>
      {/snippet}
    </SelectPrimitive.Content>
  </SelectPrimitive.Portal>
</SelectPrimitive.Root>
