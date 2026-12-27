<script lang="ts">
  import { Pagination } from 'bits-ui';
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';

  let {
    count,
    perPage = 25,
    page = $bindable(1),
    onchange,
    siblingCount = 1,
  }: {
    count: number;
    perPage?: number;
    page?: number;
    onchange?: (p: number) => void;
    siblingCount?: number;
  } = $props();
</script>

<Pagination.Root {count} {perPage} {siblingCount} bind:page onPageChange={(p) => onchange?.(p)}>
  {#snippet children({ pages, currentPage })}
    <div class="flex items-center gap-1">
      <Pagination.PrevButton class="btn btn-sm px-2" aria-label="Previous page"><ChevronLeft size={15} aria-hidden="true" /></Pagination.PrevButton>
      {#each pages as p (p.key)}
        {#if p.type === 'page'}
          <Pagination.Page page={p} class="btn btn-sm px-2 {p.value === currentPage ? 'btn-primary' : ''}" aria-label="Page {p.value}" aria-current={p.value === currentPage ? 'page' : undefined}>{p.value}</Pagination.Page>
        {:else}
          <span class="muted px-1" aria-hidden="true">…</span>
        {/if}
      {/each}
      <Pagination.NextButton class="btn btn-sm px-2" aria-label="Next page"><ChevronRight size={15} aria-hidden="true" /></Pagination.NextButton>
    </div>
  {/snippet}
</Pagination.Root>
