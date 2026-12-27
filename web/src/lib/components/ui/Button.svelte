<script lang="ts">
  import { LoaderCircle } from '@lucide/svelte';
  import type { Snippet } from 'svelte';

  let {
    variant = 'secondary',
    size = 'md',
    type = 'button',
    form,
    value,
    disabled = false,
    loading = false,
    onclick,
    class: extra = '',
    label,
    title,
    pressed = undefined,
    autofocus = false,
    children,
  }: {
    variant?: 'primary' | 'secondary' | 'danger' | 'ghost';
    size?: 'sm' | 'md' | 'lg';
    type?: 'button' | 'submit';
    /** When set, submits the form with this id (used by Dialog footers outside the <form>). */
    form?: string;
    /** Submitter value for forms that branch on which button was pressed. */
    value?: string;
    disabled?: boolean;
    loading?: boolean;
    onclick?: (e: MouseEvent) => void;
    class?: string;
    label?: string;
    title?: string;
    /** Renders aria-pressed (toggle/seg­ment buttons). */
    pressed?: boolean;
    /** Focus the button on mount (e.g. safe choice in an inline confirm). */
    autofocus?: boolean;
    children: Snippet;
  } = $props();

  function autofocusAction(node: HTMLButtonElement, enabled: boolean) {
    if (enabled) node.focus();
    return {
      update(next: boolean) {
        if (next) node.focus();
      },
    };
  }

  const variantClass = $derived(
    variant === 'primary' ? 'btn-primary' : variant === 'danger' ? 'btn-danger' : variant === 'ghost' ? 'btn-ghost' : '',
  );
  const sizeClass = $derived(size === 'sm' ? 'btn-sm' : size === 'lg' ? 'btn-lg' : '');
</script>

<button
  use:autofocusAction={autofocus}
  class="btn {variantClass} {sizeClass} {extra}"
  {type}
  {form}
  {value}
  disabled={disabled || loading}
  aria-busy={loading || undefined}
  aria-pressed={pressed}
  aria-label={label}
  {title}
  {onclick}
>
  {#if loading}<LoaderCircle size={14} class="animate-spin" aria-hidden="true" />{/if}
  {@render children()}
</button>
