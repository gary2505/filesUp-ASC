export type ContextMenuItem = {
  id: string;
  label: string;
  icon?: string;
  disabled?: boolean;
  danger?: boolean;
  keepOpen?: boolean;
  shortcut?: string;
  separatorBefore?: boolean;
};
