<script lang="ts">
  let { items }: { items: { label: string; value: string | number; unit?: string }[] } = $props();
</script>

<dl class="flex flex-wrap gap-6">
  {#each items as item (item.label)}
    <div class="flex flex-col">
      <dt class="text-xs tracking-wide text-ink-muted uppercase">{item.label}</dt>
      <dd class="font-serif text-2xl text-ink">
        {typeof item.value === "number" ? item.value.toLocaleString() : item.value}
        {#if item.unit}<span class="text-sm text-ink-muted"> {item.unit}</span>{/if}
      </dd>
    </div>
  {/each}
</dl>
