/** Translated display data only; persistence and feature permissions belong to the caller. */
export type ChoiceMenuAction = {
  id: string;
  label: string;
  icon?: string;
  disabled?: boolean;
};

export type ChoiceMenuItem = {
  id: string;
  label: string;
  description?: string;
  /** Optional SVG path, rendered with the shared fixed icon size. */
  icon?: string;
  tone?: 'success' | 'warning' | 'error' | 'info' | 'neutral';
  disabled?: boolean;
  action?: ChoiceMenuAction;
};
