<script lang="ts">
  import type { Option } from "./types";

  let {
    label,
    options,
    value = $bindable(""),
    onChange,
  }: {
    label: string;
    options: Option[];
    value?: string;
    onChange?: (value: string) => void;
  } = $props();

  const name = $props.id();
</script>

<fieldset class="flex flex-col gap-1">
  <legend class="mb-1 text-sm font-medium text-ink">{label}</legend>
  <div class="inline-flex w-fit rounded-md border border-rule bg-sunken p-0.5">
    {#each options as option (option.value)}
      <label
        class="flex min-h-9 cursor-pointer items-center rounded px-3 text-sm has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-accent {value ===
        option.value
          ? 'bg-surface font-medium text-ink'
          : 'text-ink-muted'}"
      >
        <input
          type="radio"
          class="sr-only"
          {name}
          value={option.value}
          bind:group={value}
          disabled={option.disabled}
          onchange={() => onChange?.(value)}
        />
        {option.label}
      </label>
    {/each}
  </div>
</fieldset>
