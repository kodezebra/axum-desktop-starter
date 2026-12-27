<script lang="ts">
  import { TriangleAlert } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import * as Field from './field/index.js';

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

<Field.Field class={extra}>
  <Field.Label for={forId}>{label}{required ? ' *' : ''}</Field.Label>
  {@render children()}
  {#if error}
    <Field.Error id={errorId} class="flex items-center gap-1"><TriangleAlert size={13} aria-hidden="true" />{error}</Field.Error>
  {:else if hint}
    <Field.Description class="text-xs">{hint}</Field.Description>
  {/if}
</Field.Field>
