<script lang="ts">
  import Popup from './popup.svelte';
  import Button from './button.svelte';
  import IconBtn from './icon-btn.svelte';
  import type { ChoiceMenuItem } from './choice-menu';

  type Props = {
    id: string;
    items: readonly ChoiceMenuItem[];
    ariaLabel: string;
    value?: string;
    open?: boolean;
    placeholder?: string;
    disabled?: boolean;
    width?: string;
    placement?: 'right' | 'above' | 'below-end';
    onchange?: (value: string) => void;
    onAction?: (choiceId: string, actionId: string) => void;
    onClose?: () => void;
  };
  let { id, items, ariaLabel, value = $bindable(''), open = $bindable(false), placeholder = '',
    disabled = false, width = '320px', placement = 'above', onchange, onAction, onClose
  }: Props = $props();
  let trigger = $state<HTMLButtonElement | null>(null);
  let focusedId = $state('');
  let search = '';
  let searchedAt = 0;
  const tones = { success: 'bg-success', warning: 'bg-warning', error: 'bg-error', info: 'bg-info', neutral: 'bg-neutral' };
  const encode = (key: string) => Array.from(key).map(char => char.codePointAt(0)!.toString(16)).join('-') || 'empty';
  const choiceId = (key: string) => `${id}-choice-${encode(key)}`;
  const actionId = (item: ChoiceMenuItem) => `${choiceId(item.id)}-action-${encode(item.action!.id)}`;
  const selected = $derived(items.find(item => item.id === value));
  const targets = $derived(items.filter(item => !item.disabled).flatMap(item => [choiceId(item.id),
    ...(item.action && !item.action.disabled && onAction ? [actionId(item)] : [])]));
  const initialId = $derived(selected && !selected.disabled ? choiceId(selected.id) : targets[0]);
  const focusId = $derived(targets.includes(focusedId) ? focusedId : initialId);

  $effect(() => { if (disabled) open = false; });
  $effect(() => { if (!open) { focusedId = ''; search = ''; searchedAt = 0; } });

  function choose(item: ChoiceMenuItem): void {
    if (disabled || item.disabled) return;
    open = false;
    if (value === item.id) return;
    value = item.id;
    onchange?.(item.id);
  }
  function runAction(item: ChoiceMenuItem): void {
    if (disabled || item.disabled || !item.action || item.action.disabled || !onAction) return;
    open = false;
    onAction(item.id, item.action.id);
  }
  function navigate(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
    const buttons = [...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]:not(:disabled), [role="menuitem"]:not(:disabled)')];
    if (!buttons.length) return;
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    let next: HTMLButtonElement | undefined;
    if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
      next = buttons[event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1
        : (index + (event.key === 'ArrowUp' ? -1 : 1) + buttons.length) % buttons.length];
      search = '';
    } else if (event.key.length === 1 && event.key !== ' ') {
      const now = Date.now();
      search = (now - searchedAt < 700 ? search : '') + event.key.toLocaleLowerCase();
      searchedAt = now;
      const query = [...search].every(char => char === search[0]) ? search[0]! : search;
      next = [...buttons.slice(index + 1), ...buttons.slice(0, index + 1)]
        .find(button => button.dataset.choiceSearch?.toLocaleLowerCase().startsWith(query));
    } else return;
    event.preventDefault();
    next?.focus();
    next?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
</script>

{#snippet marker(item: ChoiceMenuItem, markerId: string)}
  {#if item.icon}
    <svg id={markerId} class="icon-app-md shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path id={`${markerId}-path`} d={item.icon} /></svg>
  {:else if item.tone}
    <span id={markerId} class="h-2.5 w-2.5 shrink-0 rounded-full {tones[item.tone]}" aria-hidden="true"></span>
  {/if}
{/snippet}

<!-- CRITICAL for future agents: rich choices previously required hand-built rows. Keep selection and settings as separate sibling controls, inherit app typography, and reuse Popup's focus/close/scroll lifecycle. Arrow navigation must never change the selected value. -->
<div {id} class="min-w-0">
  <Button id={`${id}-trigger`} class="btn-ghost btn-sm max-w-full" {disabled} aria-label={`${ariaLabel}: ${selected?.label ?? placeholder}`}
    aria-haspopup="dialog" aria-expanded={open} aria-controls={open ? `${id}-popup` : undefined}
    onclick={event => { trigger = event.currentTarget; open = !open; }}>
    {#if selected}{@render marker(selected, `${id}-trigger-marker`)}{/if}
    <span id={`${id}-trigger-text`} class="min-w-0 truncate">{selected?.label ?? placeholder}</span>
    <svg id={`${id}-chevron`} class="icon-app-md shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path id={`${id}-chevron-path`} d="m6 9 6 6 6-6" /></svg>
  </Button>
  <Popup id={`${id}-popup`} bind:open title={ariaLabel} hideHeader compact preventHorizontalScroll {width} {placement} anchorEl={trigger} {onClose}>
    <div id={`${id}-menu`} role="menu" aria-label={ariaLabel} class="flex min-w-0 flex-col gap-1" tabindex={targets.length ? -1 : 0}
      data-popup-initial-focus={!targets.length || undefined} onkeydown={navigate}>
      {#each items as item (item.id)}
        <div id={`${choiceId(item.id)}-row`} role="presentation" class="flex min-w-0 items-center gap-1 rounded {value === item.id ? 'bg-primary/10' : ''}">
          <Button id={choiceId(item.id)} role="menuitemradio" aria-checked={value === item.id}
            aria-describedby={item.description ? `${choiceId(item.id)}-description` : undefined}
            class="btn-ghost btn-sm min-w-0 flex-1 justify-start whitespace-normal text-left" disabled={disabled || item.disabled}
            tabindex={focusId === choiceId(item.id) ? 0 : -1} data-popup-initial-focus={focusId === choiceId(item.id) || undefined}
            data-choice-search={item.label} onfocus={() => focusedId = choiceId(item.id)} onclick={() => choose(item)}>
            {@render marker(item, `${choiceId(item.id)}-marker`)}
            <span id={`${choiceId(item.id)}-content`} class="flex min-w-0 flex-1 flex-col items-start whitespace-normal text-left">
              <span id={`${choiceId(item.id)}-text`} class="break-words">{item.label}</span>
              {#if item.description}<span id={`${choiceId(item.id)}-description`} class="whitespace-normal break-words text-base-content/70">{item.description}</span>{/if}
            </span>
            {#if value === item.id}
              <svg id={`${choiceId(item.id)}-check`} class="icon-app-md shrink-0 text-primary" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path id={`${choiceId(item.id)}-check-path`} d="m20 6-11 11-5-5" /></svg>
            {/if}
          </Button>
          {#if item.action}
            <IconBtn id={actionId(item)} role="menuitem" label={item.action.label} disabled={disabled || item.disabled || item.action.disabled || !onAction}
              tabindex={focusId === actionId(item) ? 0 : -1} data-choice-search={item.action.label}
              onfocus={() => focusedId = actionId(item)} onclick={() => runAction(item)}>
              <svg id={`${actionId(item)}-icon`} class="icon-app-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path id={`${actionId(item)}-icon-path`} d={item.action.icon ?? 'M5 12h.01M12 12h.01M19 12h.01'} stroke-linecap="round" stroke-width="3" /></svg>
            </IconBtn>
          {/if}
        </div>
      {/each}
    </div>
  </Popup>
</div>
