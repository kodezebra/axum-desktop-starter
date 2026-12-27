<script lang="ts">
  import { TriangleAlert } from '@lucide/svelte';
  import type { Snippet } from 'svelte';

  let {
    label,
    forId,
    required = false,
    error,
    hint,
    class: extra = '',
    children,
  }: {
    label: string;
    /** Associates the label with a control id; omit for button-based controls (they carry their own aria-label). */
    forId?: string;
    required?: boolean;
    error?: string;
    hint?: string;
    class?: string;
    children: Snippet;
  } = $props();

  const errorId = $derived(forId ? `${forId}-error` : undefined);
</script>

<div class="field {extra}">
  {#if forId}
    <label class="label" for={forId}>{label}{required ? ' *' : ''}</label>
  {:else}
    <span class="label">{label}{required ? ' *' : ''}</span>
  {/if}
  {@render children()}
  {#if error}
    <p id={errorId} class="flex items-center gap-1 text-sm text-danger" role="alert"><TriangleAlert size={13} aria-hidden="true" />{error}</p>
  {:else if hint}
    <p class="muted text-xs">{hint}</p>
  {/if}
</div>
