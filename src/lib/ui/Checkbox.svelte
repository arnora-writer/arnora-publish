<script lang="ts">
  let {
    label,
    checked = $bindable(false),
    disabled = false,
    helper = "",
    onChange,
  }: {
    label: string;
    checked?: boolean;
    disabled?: boolean;
    helper?: string;
    onChange?: (checked: boolean) => void;
  } = $props();

  const id = $props.id();
</script>

<div class="flex items-start gap-3">
  <input
    {id}
    type="checkbox"
    bind:checked
    {disabled}
    aria-describedby={helper ? `${id}-help` : undefined}
    class="mt-0.5 h-5 w-5 accent-accent"
    onchange={() => onChange?.(checked)}
  />
  <div class="flex flex-col gap-0.5">
    <label for={id} class="text-sm text-ink">{label}</label>
    {#if helper}<p id="{id}-help" class="text-sm text-ink-muted">{helper}</p>{/if}
  </div>
</div>
