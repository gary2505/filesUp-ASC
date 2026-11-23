/** Display data only; the feature supplies translated labels and owns saving. */
export type CheckboxGroupItem<T extends string = string> = {
  id: T;
  label: string;
  description?: string;
  disabled?: boolean;
};
