/** One choice in a Select or SegmentedControl. */
export interface Option {
  value: string;
  label: string;
  disabled?: boolean;
}

export type Tone = "info" | "success" | "warning" | "error";

/** Tailwind classes for each tone, shared by Notice and Badge. */
export const toneClasses: Record<Tone | "neutral", string> = {
  neutral: "bg-sunken text-ink border-rule",
  info: "bg-accent-soft text-ink border-accent",
  success: "bg-success-soft text-success border-success",
  warning: "bg-warning-soft text-warning border-warning",
  error: "bg-danger-soft text-danger border-danger",
};
