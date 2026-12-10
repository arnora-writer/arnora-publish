<script lang="ts">
  let {
    label,
    value = $bindable(""),
    type = "text",
    multiline = false,
    helper = "",
    error = "",
    required = false,
    disabled = false,
    placeholder = "",
    id,
    onChange,
  }: {
    label: string;
    value?: string;
    type?: "text" | "number" | "url" | "email" | "search";
    multiline?: boolean;
    helper?: string;
    error?: string;
    required?: boolean;
    disabled?: boolean;
    placeholder?: string;
    id?: string;
    onChange?: (value: string) => void;
  } = $props();

  const uid = $props.id();
  const fieldId = $derived(id ?? uid);
  const describedBy = $derived(
    [error && `${fieldId}-error`, helper && `${fieldId}-help`].filter(Boolean).join(" ") ||
      undefined
  );
  const control =
    "w-full rounded-md border bg-surface px-3 py-2 text-sm text-ink disabled:bg-disabled disabled:text-on-disabled";
</script>

<div class="flex flex-col gap-1">
  <label for={fieldId} class="text-sm font-medium text-ink">
    {label}{#if required}<span class="text-danger" aria-hidden="true"> *</span>{/if}
  </label>
  {#if multiline}
    <textarea
      id={fieldId}
      bind:value
      {required}
      {disabled}
      {placeholder}
      rows="4"
      aria-invalid={error ? true : undefined}
      aria-describedby={describedBy}
      class="{control} {error ? 'border-danger' : 'border-rule'}"
      oninput={(event) => onChange?.(event.currentTarget.value)}
    ></textarea>
  {:else}
    <input
      id={fieldId}
      {type}
      bind:value
      {required}
      {disabled}
      {placeholder}
      aria-invalid={error ? true : undefined}
      aria-describedby={describedBy}
      class="min-h-10 {control} {error ? 'border-danger' : 'border-rule'}"
      oninput={(event) => onChange?.(event.currentTarget.value)}
    />
  {/if}
  {#if error}<p id="{fieldId}-error" class="text-sm text-danger">{error}</p>{/if}
  {#if helper}<p id="{fieldId}-help" class="text-sm text-ink-muted">{helper}</p>{/if}
</div>
