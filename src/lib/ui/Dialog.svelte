<script lang="ts">
  import { untrack, type Snippet } from "svelte";

  let {
    open = $bindable(false),
    title,
    subtitle = "",
    wide = false,
    children,
    footer,
    onClose,
  }: {
    open?: boolean;
    title: string;
    subtitle?: string;
    wide?: boolean;
    children?: Snippet;
    footer?: Snippet;
    onClose?: () => void;
  } = $props();

  const id = $props.id();
  let el: HTMLDialogElement | undefined = $state();

  // jsdom has no showModal, so fall back to the open attribute there.
  $effect(() => {
    if (!el) return;
    if (open && !el.open) {
      if (typeof el.showModal === "function") el.showModal();
      else el.setAttribute("open", "");
    } else if (!open && el.open) {
      // However the dialog was closed (its own button, Escape or the parent), say so once.
      if (typeof el.close === "function") el.close();
      else el.removeAttribute("open");
      untrack(() => onClose?.());
    }
  });

  function close() {
    open = false;
  }
</script>

<dialog
  bind:this={el}
  aria-labelledby={id}
  class="m-auto max-h-[85vh] w-[calc(100%-2rem)] rounded-lg border border-rule bg-surface p-0 text-ink shadow-xl {wide
    ? 'max-w-3xl'
    : 'max-w-lg'}"
  onclose={() => {
    if (open) {
      open = false;
      onClose?.();
    }
  }}
  oncancel={(e) => {
    e.preventDefault();
    close();
  }}
>
  {#if open}
    <div class="flex max-h-[85vh] flex-col">
      <header class="flex items-start justify-between gap-4 border-b border-rule px-6 py-4">
        <div>
          <h2 {id} class="font-serif text-xl">{title}</h2>
          {#if subtitle}<p class="mt-1 text-sm text-ink-muted">{subtitle}</p>{/if}
        </div>
        <button
          type="button"
          class="min-h-10 min-w-10 rounded-md text-ink-muted hover:bg-sunken"
          aria-label="Close"
          onclick={close}>✕</button
        >
      </header>
      <div class="min-h-0 flex-1 overflow-y-auto px-6 py-4">{@render children?.()}</div>
      {#if footer}
        <footer class="flex justify-end gap-2 border-t border-rule px-6 py-4">
          {@render footer()}
        </footer>
      {/if}
    </div>
  {/if}
</dialog>
