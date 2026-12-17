<script lang="ts">
  import { LoaderCircle } from 'lucide-svelte';
  import type { Snippet } from 'svelte';

  let {
    variant = 'secondary',
    size = 'md',
    type = 'button',
    form,
    disabled = false,
    loading = false,
    onclick,
    class: extra = '',
    label,
    title,
    children,
  }: {
    variant?: 'primary' | 'secondary' | 'danger' | 'ghost';
    size?: 'sm' | 'md' | 'lg';
    type?: 'button' | 'submit';
    /** When set, submits the form with this id (used by Dialog footers outside the <form>). */
    form?: string;
    disabled?: boolean;
    loading?: boolean;
    onclick?: (e: MouseEvent) => void;
    class?: string;
    label?: string;
    title?: string;
    children: Snippet;
  } = $props();

  const variantClass = $derived(
    variant === 'primary' ? 'btn-primary' : variant === 'danger' ? 'btn-danger' : variant === 'ghost' ? 'btn-ghost' : '',
  );
  const sizeClass = $derived(size === 'sm' ? 'btn-sm' : size === 'lg' ? 'btn-lg' : '');
</script>

<button
  class="btn {variantClass} {sizeClass} {extra}"
  {type}
  {form}
  disabled={disabled || loading}
  aria-busy={loading || undefined}
  aria-label={label}
  {title}
  {onclick}
>
  {#if loading}<LoaderCircle size={14} class="animate-spin" aria-hidden="true" />{/if}
  {@render children()}
</button>
