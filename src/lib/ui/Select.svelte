<script lang="ts">
  import type { Option } from "./types";

  let {
    label,
    value = $bindable(""),
    options,
    helper = "",
    disabled = false,
    hideLabel = false,
    onChange,
  }: {
    label: string;
    value?: string;
    options: Option[];
    helper?: string;
    disabled?: boolean;
    /** Keep the label for screen readers only, for a select inside a list row. */
    hideLabel?: boolean;
    onChange?: (value: string) => void;
  } = $props();

  const id = $props.id();
</script>

<div class="flex flex-col gap-1">
  <label for={id} class="text-sm font-medium text-ink" class:sr-only={hideLabel}>{label}</label>
  <select
    {id}
    bind:value
    {disabled}
    aria-describedby={helper ? `${id}-help` : undefined}
    class="min-h-10 w-full rounded-md border border-rule bg-surface px-3 text-sm text-ink disabled:bg-disabled disabled:text-on-disabled"
    onchange={() => onChange?.(value)}
  >
    {#each options as option (option.value)}
      <option value={option.value} disabled={option.disabled}>{option.label}</option>
    {/each}
  </select>
  {#if helper}<p id="{id}-help" class="text-sm text-ink-muted">{helper}</p>{/if}
</div>
