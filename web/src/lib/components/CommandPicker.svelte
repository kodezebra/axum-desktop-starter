<script lang="ts">
  import { Command, Popover } from 'bits-ui';
  import { Check, ChevronDown, Loader2, Search, X } from 'lucide-svelte';
  import { tick } from 'svelte';
  import { ugx } from '../api';
  import type { Snippet } from 'svelte';

  export interface CommandOption {
    id: string;
    label: string;
    detail?: string;
    keywords?: string[];
    /** Multi mode: contributes to the chips total when set. */
    price?: number;
    [key: string]: unknown;
  }

  /**
   * The house picker for searchable/dynamic lists (patients, medicines,
   * tests, accounts…): shadcn-svelte combobox pattern — a button trigger
   * showing the selection, with a bits-ui Command search inside a
   * portalled Popover. Picking closes the popover and returns focus to
   * the trigger so keyboard flow continues through the form; `Esc` or
   * click-away cancels without changing the selection.
   *
   * Modes: `single` binds `value`; `multi` binds `picked`, stays open
   * across picks (click a checked item again to remove it), and renders
   * removable chips with a price total. `asyncSearch` disables bits
   * filtering — the parent replaces `options` with (debounced) server
   * results and sets `loading` while searching. Fixed short option sets
   * keep using ui/Select instead.
   */
  let {
    options,
    mode = 'single',
    value = $bindable(''),
    picked = $bindable<string[]>([]),
    placeholder = 'Search…',
    ariaLabel = 'Search',
    inputId = undefined,
    allowEmpty = false,
    asyncSearch = false,
    loading = false,
    selectedDisplay = 'chip',
    emptyText = 'No matches.',
    onQueryChange,
    onFocusInput,
    onSelectOption,
    itemExtra,
  }: {
    options: CommandOption[];
    mode?: 'single' | 'multi';
    value?: string;
    picked?: string[];
    placeholder?: string;
    ariaLabel?: string;
    inputId?: string;
    allowEmpty?: boolean;
    asyncSearch?: boolean;
    loading?: boolean;
    selectedDisplay?: 'chip' | 'input';
    emptyText?: string;
    onQueryChange?: (query: string) => void;
    onFocusInput?: () => void;
    onSelectOption?: (option: CommandOption) => void;
    itemExtra?: Snippet<[{ option: CommandOption }]>;
  } = $props();
  // `selectedDisplay`/`allowEmpty` are accepted for call-site compatibility;
  // the trigger now always displays the selection (chip/input modes unified).

  let query = $state('');
  let open = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  // Remember picked options so chips/totals survive async result changes
  // replacing `options` (a picked item may leave the current result page).
  let pickedOptions = $state<Record<string, CommandOption>>({});
  const findOption = (id: string) => options.find((o) => o.id === id) ?? pickedOptions[id];

  const selectedOption = $derived(value ? findOption(value) : undefined);
  const total = $derived(picked.reduce((s, id) => s + (findOption(id)?.price ?? 0), 0));
  const hasPrices = $derived(options.some((o) => o.price != null) || picked.some((id) => findOption(id)?.price != null));
  const isChecked = (id: string) => (mode === 'multi' ? picked.includes(id) : id === value);

  // Fresh search each time the popover opens; focus the search input.
  let wasOpen = false;
  $effect(() => {
    if (open && !wasOpen) {
      query = '';
      onFocusInput?.();
      onQueryChange?.('');
      requestAnimationFrame(() => inputEl?.focus());
    }
    wasOpen = open;
  });

  function focusTrigger() {
    tick().then(() => {
      triggerEl?.focus() ?? (inputId ? document.getElementById(inputId)?.focus() : undefined);
    });
  }

  function pick(option: CommandOption) {
    pickedOptions = { ...pickedOptions, [option.id]: option };
    if (mode === 'multi') {
      if (picked.includes(option.id)) {
        picked = picked.filter((id) => id !== option.id);
      } else {
        picked = [...picked, option.id];
        onSelectOption?.(option);
      }
      query = '';
      onQueryChange?.('');
      requestAnimationFrame(() => inputEl?.focus());
      return;
    }
    value = option.id;
    open = false;
    onSelectOption?.(option);
    focusTrigger();
  }

  function clearSingle() {
    if (value) {
      const next = { ...pickedOptions };
      delete next[value];
      pickedOptions = next;
    }
    value = '';
    query = '';
    onSelectOption?.({ id: '', label: '' });
    focusTrigger();
  }

  function handleInput(v: string) {
    query = v;
    onQueryChange?.(v);
  }
</script>

<Popover.Root bind:open>
  <div class="input flex min-w-0 items-center gap-1 pr-1">
    <Popover.Trigger
      bind:ref={triggerEl}
      id={inputId}
      class="flex min-w-0 flex-1 items-center justify-between gap-2 text-left"
      aria-label={ariaLabel}
    >
      <span class="flex min-w-0 items-center gap-2">
        {#if mode === 'multi'}
          {#if picked.length}
            <span class="truncate">{picked.length} selected</span>
          {:else}
            <span class="muted truncate">{placeholder}</span>
          {/if}
        {:else if selectedOption}
          <span class="truncate">{selectedOption.label}</span>
          {#if selectedOption.detail}<span class="muted truncate text-xs">{selectedOption.detail}</span>{/if}
        {:else}
          <span class="muted truncate">{placeholder}</span>
        {/if}
      </span>
      <ChevronDown size={15} class="muted shrink-0" aria-hidden="true" />
    </Popover.Trigger>
    {#if mode === 'single' && value && selectedOption}
      <button type="button" class="btn shrink-0 px-1.5" aria-label={`Clear ${ariaLabel.toLowerCase()}`} onclick={clearSingle}>
        <X size={14} />
      </button>
    {/if}
  </div>
  <Popover.Portal>
    <Popover.Content
      align="start"
      side="bottom"
      sideOffset={6}
      collisionPadding={{ top: 12, bottom: 12, left: 12, right: 12 }}
      class="z-50 w-(--bits-floating-anchor-width) min-w-56 max-w-[92vw] overflow-hidden rounded-xl border border-border bg-surface text-ink shadow-xl outline-none"
    >
      <Command.Root shouldFilter={!asyncSearch} loop disableInitialScroll class="flex flex-col">
        <div class="flex h-10 items-center gap-2 border-b border-border px-3">
          <Search size={16} class="muted shrink-0" aria-hidden="true" />
          <Command.Input
            bind:value={query}
            ref={inputEl}
            class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-[var(--muted)]"
            {placeholder}
            aria-label={ariaLabel}
            autocomplete="off"
            oninput={(e) => handleInput((e.currentTarget as HTMLInputElement).value)}
          />
        </div>
        <Command.List class="max-h-(--bits-floating-available-height) overflow-y-auto p-1 outline-none">
          {#if loading}
            <div class="flex items-center justify-center gap-2 py-6 text-sm" role="status">
              <Loader2 size={16} class="animate-spin" aria-hidden="true" />
              <span class="muted">Searching…</span>
            </div>
          {:else}
            <Command.Empty class="muted py-6 text-center text-sm">{emptyText}</Command.Empty>
            <Command.Group>
              {#each options as option (option.id)}
                <Command.Item
                  value={`${option.id} ${option.label} ${option.detail ?? ''}`}
                  keywords={option.keywords ?? []}
                  data-checked={isChecked(option.id) || undefined}
                  onSelect={() => pick(option)}
                  class="bits-command-item flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm"
                >
                  <span class="w-4 shrink-0">{#if isChecked(option.id)}<Check size={14} />{/if}</span>
                  <span class="min-w-0 truncate">
                    <span>{option.label}</span>
                    {#if option.detail}<span class="muted"> · {option.detail}</span>{/if}
                  </span>
                  {@render itemExtra?.({ option })}
                  {#if option.price != null}
                    <span class="muted ml-auto shrink-0 text-xs">{ugx(option.price)}</span>
                  {/if}
                </Command.Item>
              {/each}
            </Command.Group>
          {/if}
        </Command.List>
      </Command.Root>
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>

{#if mode === 'multi' && picked.length}
  <div class="mt-2 flex flex-wrap items-center gap-1">
    <span class="muted text-xs">Selected:</span>
    {#each picked as id (id)}
      {@const option = findOption(id)}
      {#if option}
        <button
          type="button"
          class="flex items-center gap-1 rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2"
          aria-label={`Remove ${option.label}`}
          onclick={() => (picked = picked.filter((x) => x !== id))}
        >
          {option.label} <X size={11} aria-hidden="true" />
        </button>
      {/if}
    {/each}
    {#if hasPrices}
      <span class="ml-auto text-sm font-semibold">{ugx(total)}</span>
    {/if}
  </div>
{/if}
