import type { Component } from 'svelte';
import PopupExample from './popup-example.svelte';
import ContextMenuExample from './context-menu-example.svelte';
import InputExample from './input-example.svelte';
import CheckboxGroupExample from './checkbox-group-example.svelte';
import ScrollbarExample from './scrollbar-example.svelte';
import SnippetParamsExample from './snippet-params-example.svelte';
import AccordionExample from './accordion-example.svelte';
import ButtonExample from './button-example.svelte';
import ChoiceMenuExample from './choice-menu-example.svelte';
import GridViewExample from './grid-view-example.svelte';
import IconButtonExample from './icon-btn-example.svelte';
import SelectExample from './select-example.svelte';
import SaveCopyExample from './save-copy-example.svelte';
import SwitcherExample from './switcher-example.svelte';
import TabsExample from './tabs-example.svelte';
import ArrowButtonExample from './arrow-btn-example.svelte';

type Example = {
  id: string;
  group: 'tpl' | 'snippets';
  title: string;
  description: string;
  /** Markdown paragraph with optional inline code. */
  note: string;
  component: Component;
};

// 🔍 SEARCH: examples-registry
// CRITICAL for future agents: the workshop and agent discovery share this catalog of prop-free fixtures.
export const examples: readonly Example[] = [
  {
    id: 'popup', group: 'tpl', title: 'Popup', component: PopupExample,
    description: 'Named header actions, initial input focus and dismissal reasons.',
    note: 'Put `data-popup-no-drag="true"` on header buttons to preserve pointer activation.'
  },
  {
    id: 'context-menu', group: 'tpl', title: 'Context Menu', component: ContextMenuExample,
    description: 'File actions with pointer positioning, a keyboard trigger and local callbacks.',
    note: 'Pass viewport coordinates as `point` for pointer invocation, or `anchorEl` for keyboard activation.'
  },
  {
    id: 'input', group: 'tpl', title: 'Input', component: InputExample,
    description: 'A labeled input with a bound value, validation and feedback on blur.',
    note: 'Match the label to the input `id` and connect the feedback with `describedBy`.'
  },
  {
    id: 'checkbox-group', group: 'tpl', title: 'Checkbox Group', component: CheckboxGroupExample,
    description: 'Independent settings with a bound draft, a disabled item and a change callback.',
    note: 'Bind a draft `value` when the caller offers Save and Cancel.'
  },
  {
    id: 'scrollbar', group: 'tpl', title: 'Scrollbar', component: ScrollbarExample,
    description: 'Vertical scrolling and optional horizontal scrolling in a bounded viewport.',
    note: 'Set a height on the viewport and turn on `x` when wide content should scroll.'
  },
  {
    id: 'accordion', group: 'tpl', title: 'Accordion', component: AccordionExample,
    description: 'Independently expandable sections with caller-owned state.',
    note: 'Replace `openSections` with a new Set to make toggles reactive.'
  },
  {
    id: 'button', group: 'tpl', title: 'Button', component: ButtonExample,
    description: 'A text action with a loading spinner and disabled state.',
    note: '`loading` disables activation and keeps space for the original label.'
  },
  {
    id: 'choice-menu', group: 'tpl', title: 'Choice Menu', component: ChoiceMenuExample,
    description: 'Rich choices with descriptions, status dots and separate row actions.',
    note: 'Use `onAction` for row commands and `onchange` for selected values.'
  },
  {
    id: 'grid-view', group: 'tpl', title: 'Grid View', component: GridViewExample,
    description: 'A scrollable table with a sticky header and detail rows, plus a list layout.',
    note: 'Provide `tr` elements in table mode. Set `data-grid-has-detail` on a row with a visible detail row immediately after it.'
  },
  {
    id: 'icon-btn', group: 'tpl', title: 'Icon Button', component: IconButtonExample,
    description: 'Icon-only actions with accessible names, pressed state and danger styling.',
    note: 'Supply the accessible name through `label` and mark the SVG as decorative.'
  },
  {
    id: 'arrow-btn', group: 'tpl', title: 'Arrow Button', component: ArrowButtonExample,
    description: 'A directional arrow with active and inactive states and a progress fill inside the button.',
    note: 'Pass `percent` from 0 to 100 while work runs and `null` to show the arrow again; disable the button for that time.'
  },
  {
    id: 'select', group: 'tpl', title: 'Select', component: SelectExample,
    description: 'Single-value selection with a disabled option and rollback on rejection.',
    note: 'Return `false` from `onchange` to reject a change and restore the previous value.'
  },
  {
    id: 'save-copy', group: 'tpl', title: 'Save Copy Dialog', component: SaveCopyExample,
    description: 'A save-a-copy dialog: name input with extension suffix, format select, folder menu and footer actions.',
    note: 'Rows in `folderMenu` must call the provided `close()` after selecting so the dropdown dismisses.'
  },
  {
    id: 'switcher', group: 'tpl', title: 'Switcher', component: SwitcherExample,
    description: 'A controlled switch with a stable label and visible on/off text.',
    note: 'Feed `checked` back from `onchange` so the input and its visible state agree.'
  },
  {
    id: 'tabs', group: 'tpl', title: 'Tabs', component: TabsExample,
    description: 'Select, add, close and reorder tabs in a bounded strip with overflow.',
    note: 'Update `activeTabId` and `tabs` in the caller. Right-click a visible tab for its commands.'
  },
  {
    id: 'snippet-params', group: 'snippets', title: 'Snippet with parameters', component: SnippetParamsExample,
    description: 'A child renders each item with the parent’s typed row snippet.',
    note: 'The child declares a tuple signature such as `Snippet<[Row, number]>` and passes both arguments to the snippet.'
  }
];
