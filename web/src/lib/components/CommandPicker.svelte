<script lang="ts">
  import { Command } from 'bits-ui';
  import { X } from 'lucide-svelte';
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
   * tests, accounts…), built on bits-ui Command: type to filter,
   * arrows+Enter or click to pick, closes on pick/Escape/focus-out.
   * Fixed short option sets keep using ui/Select instead.
   *
   * Modes: `single` binds `value`; `multi` binds `picked` and renders
   * removable chips with a price total. `asyncSearch` disables bits
   * filtering — the parent replaces `options` with server results.
   * `selectedDisplay: 'chip'` shows a clearable selected row;
   * `'input'` leaves the label in the input (wrappers with their own
   * selected card should simply not render the picker when selected).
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
    selectedDisplay?: 'chip' | 'input';
    emptyText?: string;
    onQueryChange?: (query: string) => void;
    onFocusInput?: () => void;
    onSelectOption?: (option: CommandOption) => void;
    itemExtra?: Snippet<[{ option: CommandOption }]>;
  } = $props();

  let query = $state('');
  let open = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  // Remember picked options so chips/totals survive async result changes
  // replacing `options` (a picked item may leave the current result page).
  let pickedOptions = $state<Record<string, CommandOption>>({});
  const findOption = (id: string) => options.find((o) => o.id === id) ?? pickedOptions[id];

  const selectedOption = $derived(value ? findOption(value) : undefined);
  const visibleOptions = $derived(mode === 'multi' ? options.filter((o) => !picked.includes(o.id)) : options);
  const showChip = $derived(mode === 'single' && selectedDisplay === 'chip' && Boolean(value) && Boolean(selectedOption));
  const total = $derived(picked.reduce((s, id) => s + (findOption(id)?.price ?? 0), 0));
  const hasPrices = $derived(options.some((o) => o.price != null));

  function restoreInputLabel() {
    query = mode === 'single' && selectedDisplay === 'input' ? (selectedOption?.label ?? '') : '';
  }

  function pick(option: CommandOption) {
    pickedOptions = { ...pickedOptions, [option.id]: option };
    if (mode === 'multi') {
      picked = [...picked, option.id];
      query = '';
    } else {
      value = option.id;
      restoreInputLabel();
    }
    open = false;
    onSelectOption?.(option);
    requestAnimationFrame(() => inputEl?.focus());
  }

  function clearSingle() {
    if (value) {
      const next = { ...pickedOptions };
      delete next[value];
      pickedOptions = next;
    }
    value = '';
    query = '';
    open = false;
    onSelectOption?.({ id: '', label: '' });
    requestAnimationFrame(() => inputEl?.focus());
  }

  // In input-display mode the field shows the selected label while
  // closed; focusing it starts a fresh search.
  function handleFocus() {
    open = true;
    if (mode === 'single' && selectedDisplay === 'input' && selectedOption && query === selectedOption.label) {
      query = '';
    }
    onFocusInput?.();
    onQueryChange?.(query);
  }

  function handleInput(v: string) {
    query = v;
    open = true;
    onQueryChange?.(v);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      open = false;
      restoreInputLabel();
    }
  }

  function onFocusOut(e: FocusEvent) {
    const next = e.relatedTarget as Node | null;
    if (!next || !(e.currentTarget as HTMLElement).contains(next)) {
      open = false;
      restoreInputLabel();
    }
  }
</script>

<div class="relative" onfocusout={onFocusOut}>
  {#if showChip}
    <div class="input flex items-center gap-2">
      <span class="min-w-0 truncate">
        <span class="font-semibold">{selectedOption!.label}</span>
        {#if selectedOption!.detail}
          <span class="muted"> · {selectedOption!.detail}</span>
        {/if}
      </span>
      <button type="button" class="btn ml-auto shrink-0 px-1.5" aria-label={`Clear ${ariaLabel.toLowerCase()}`} onclick={clearSingle}>
        <X size={14} />
      </button>
    </div>
  {:else}
    <Command.Root label={ariaLabel} shouldFilter={!asyncSearch} loop disableInitialScroll>
      <Command.Input
        id={inputId}
        bind:value={query}
        ref={inputEl}
        class="input"
        {placeholder}
        autocomplete="off"
        aria-label={ariaLabel}
        onfocus={handleFocus}
        oninput={(e) => handleInput((e.currentTarget as HTMLInputElement).value)}
        onkeydown={onKeydown}
      />
      {#if open}
        <Command.List class="absolute top-full z-20 mt-1 max-h-56 w-full overflow-auto rounded-lg border border-border bg-surface shadow-lg">
          <Command.Empty class="muted px-3 py-2 text-sm">{emptyText}</Command.Empty>
          {#each visibleOptions as option (option.id)}
            <Command.Item
              value={`${option.id} ${option.label} ${option.detail ?? ''}`}
              keywords={option.keywords ?? []}
              onSelect={() => pick(option)}
              class="bits-command-item flex w-full cursor-pointer items-center gap-2 px-3 py-1.5 text-left text-sm"
            >
              <span class="min-w-0 truncate">
                {option.label}
                {#if option.detail}<span class="muted"> · {option.detail}</span>{/if}
              </span>
              {@render itemExtra?.({ option })}
              {#if option.price != null}
                <span class="muted ml-auto shrink-0 text-xs">{ugx(option.price)}</span>
              {/if}
            </Command.Item>
          {/each}
        </Command.List>
      {/if}
    </Command.Root>
  {/if}
</div>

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
