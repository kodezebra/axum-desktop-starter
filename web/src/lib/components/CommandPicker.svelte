<script lang="ts">
  import { Button } from './ui/button/index.js';
  import { Combobox, Command, Popover } from 'bits-ui';
  import { Check, ChevronDown, Loader2, Search, X } from '@lucide/svelte';
  import { tick } from 'svelte';
  import { ugx } from '../api';
  import { highlightSegments, optionMatches, preferredSide } from '../pickerUtils';
  import type { Snippet } from 'svelte';

  export interface CommandOption {
    id: string;
    label: string;
    detail?: string;
    keywords?: string[];
    /** Heading for grouped rendering (e.g. "Open encounters", lab category). */
    group?: string;
    /** Multi mode: contributes to the chips total when set. */
    price?: number;
    [key: string]: unknown;
  }

  /**
   * The house picker for searchable/dynamic lists (patients, medicines,
   * tests, accounts…).
   *
   * - `single` (default): inline combobox — the field itself is the search
   *   input (bits-ui Combobox, APG pattern; DOM focus stays on the input,
   *   `Esc`/blur discards the typed fragment, nothing auto-commits).
   * - `multi`: popover command list that stays open across picks, with
   *   removable chips and a price total below — batch picking where the
   *   open-once cost is paid once, not per item.
   *
   * Fixed short option sets (≤10) keep using ui/Select instead.
   * Async mode (`asyncSearch`): bits filtering is off for the popover and
   * inline filtering is skipped — the parent replaces `options` with
   * (debounced) server results and sets `loading` while searching; pass
   * `error`/`onRetry` to surface failures instead of a false empty list.
   * Both renderers prefer opening below the field and only flip above
   * when <160px remains below (see pickerUtils.preferredSide).
   */
  let {
    options,
    mode = 'single',
    // No fallback: tolerate callers binding a possibly-undefined source
    // (a $bindable('') fallback makes Svelte throw props_invalid_value).
    value = $bindable(),
    picked = $bindable<string[]>([]),
    placeholder = 'Search…',
    ariaLabel = 'Search',
    inputId = undefined,
    allowEmpty = false,
    asyncSearch = false,
    loading = false,
    error = null,
    selectedDisplay = 'chip',
    emptyText = 'No matches.',
    onQueryChange,
    onFocusInput,
    onSelectOption,
    onRetry,
    itemExtra,
  }: {
    options: CommandOption[];
    mode?: 'single' | 'multi';
    value?: string;
    picked?: string[];
    placeholder?: string;
    ariaLabel?: string;
    inputId?: string;
    /** Accepted for call-site compatibility; clearing is always offered when a value is set. */
    allowEmpty?: boolean;
    asyncSearch?: boolean;
    loading?: boolean;
    /** Failure message from the parent's search; renders a Retry affordance. */
    error?: string | null;
    selectedDisplay?: 'chip' | 'input';
    emptyText?: string;
    onQueryChange?: (query: string) => void;
    onFocusInput?: () => void;
    onSelectOption?: (option: CommandOption) => void;
    onRetry?: () => void;
    itemExtra?: Snippet<[{ option: CommandOption }]>;
  } = $props();
  // `selectedDisplay`/`allowEmpty` are accepted for call-site compatibility;
  // single mode always displays the selection in the input.

  let query = $state('');
  let open = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let popSide = $state<'bottom' | 'top'>('bottom');
  // Remember picked options so chips/totals survive async result changes
  // replacing `options` (a picked item may leave the current result page).
  let pickedOptions = $state<Record<string, CommandOption>>({});
  const findOption = (id: string) => options.find((o) => o.id === id) ?? pickedOptions[id];

  const selectedOption = $derived(value ? findOption(value) : undefined);
  const total = $derived(picked.reduce((s, id) => s + (findOption(id)?.price ?? 0), 0));
  const hasPrices = $derived(options.some((o) => o.price != null) || picked.some((id) => findOption(id)?.price != null));
  const isChecked = (id: string) => (mode === 'multi' ? picked.includes(id) : id === value);

  const searchable = (o: CommandOption) => `${o.label} ${o.detail ?? ''} ${(o.keywords ?? []).join(' ')}`;
  // Inline single: client-filter sync lists; async lists arrive pre-filtered.
  const visibleOptions = $derived(
    mode === 'single' && !asyncSearch ? options.filter((o) => optionMatches(searchable(o), query)) : options,
  );
  interface OptionGroup {
    label: string | undefined;
    items: CommandOption[];
  }
  const groupOptions = (list: CommandOption[]): OptionGroup[] => {
    const groups: OptionGroup[] = [];
    for (const option of list) {
      const g = groups.find((x) => x.label === option.group);
      if (g) g.items.push(option);
      else groups.push({ label: option.group, items: [option] });
    }
    return groups;
  };
  const visibleGroups = $derived(groupOptions(visibleOptions));
  const popoverGroups = $derived(groupOptions(options));

  // --- popover (multi) mode -------------------------------------------------
  let wasOpen = false;
  $effect(() => {
    if (open && !wasOpen) {
      popSide = preferredSide(triggerEl);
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

  // --- inline combobox (single) mode ----------------------------------------
  let lastEmitted = value ?? '';
  let reverting = false;

  /** Restore the input text to the committed label without notifying the parent's search. */
  function syncInputText(text: string) {
    if (!inputEl) return;
    reverting = true;
    inputEl.value = text;
    inputEl.dispatchEvent(new Event('input', { bubbles: true }));
    queueMicrotask(() => (reverting = false));
  }

  // External value changes (parent sets `value`) sync the displayed label,
  // unless the user is mid-edit in the field.
  $effect(() => {
    void value;
    void selectedOption?.label;
    if (mode !== 'single' || !inputEl || open) return;
    if (document.activeElement === inputEl) return;
    const lbl = selectedOption?.label ?? '';
    if (inputEl.value !== lbl) syncInputText(lbl);
  });

  function handleComboValueChange(v: string) {
    value = v;
    const opt = v ? findOption(v) : undefined;
    if (opt) pickedOptions = { ...pickedOptions, [opt.id]: opt };
    query = '';
    if (v !== lastEmitted) {
      lastEmitted = v;
      if (opt) onSelectOption?.(opt);
    }
  }

  function handleComboFocus(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    // Editing a committed value starts a fresh search: select-all so the
    // first keystroke replaces the label instead of appending to it.
    if (value) el.select();
    popSide = preferredSide(el);
    if (!open) {
      open = true;
      onFocusInput?.();
    }
  }

  function handleComboInput(e: Event) {
    if (reverting) return;
    const v = (e.currentTarget as HTMLInputElement).value;
    query = v;
    onQueryChange?.(v);
  }

  function toggleCombo() {
    if (open) {
      open = false;
      return;
    }
    popSide = preferredSide(inputEl);
    inputEl?.focus();
  }

  function clearCombo() {
    if (value) {
      const next = { ...pickedOptions };
      delete next[value];
      pickedOptions = next;
    }
    value = '';
    lastEmitted = '';
    query = '';
    syncInputText('');
    onSelectOption?.({ id: '', label: '' });
    inputEl?.focus();
  }
</script>

{#snippet highlighted(text: string)}
  {#each highlightSegments(text, query) as seg (seg.text + String(seg.match))}
    {#if seg.match}<strong class="font-semibold text-foreground">{seg.text}</strong>{:else}{seg.text}{/if}
  {/each}
{/snippet}

{#snippet itemInner(option: CommandOption)}
  <span class="w-4 shrink-0">{#if isChecked(option.id)}<Check size={14} />{/if}</span>
  <span class="min-w-0 truncate">
    <span>{@render highlighted(option.label)}</span>
    {#if option.detail}<span class="text-muted-foreground"> · {@render highlighted(option.detail)}</span>{/if}
  </span>
  {@render itemExtra?.({ option })}
  {#if option.price != null}
    <span class="text-muted-foreground ml-auto shrink-0 text-xs">{ugx(option.price)}</span>
  {/if}
{/snippet}

{#snippet statusRows()}
  {#if error}
    <div class="flex items-center justify-center gap-2 px-3 py-2 text-sm" role="alert">
      <span class="text-destructive">{error}</span>
      {#if onRetry}<Button variant="secondary" type="button" class="shrink-0 px-2 py-0.5 text-xs" onclick={() => onRetry?.()}>Retry</Button>{/if}
    </div>
  {:else if loading}
    <div class="flex items-center justify-center gap-2 py-6 text-sm" role="status">
      <Loader2 size={16} class="animate-spin" aria-hidden="true" />
      <span class="text-muted-foreground">Searching…</span>
    </div>
  {/if}
{/snippet}

{#if mode === 'single'}
  <Combobox.Root
    type="single"
    value={value ?? ''}
    bind:open
    items={visibleOptions.map((o) => ({ value: o.id, label: o.label }))}
    loop
    allowDeselect={false}
    onValueChange={handleComboValueChange}
    onOpenChangeComplete={(o) => {
      if (!o) {
        query = '';
        syncInputText(selectedOption?.label ?? '');
        // Focus stays in the field after a pick: select the committed label
        // so retyping starts a fresh search instead of appending to it.
        if (value) inputEl?.select();
      }
    }}
  >
    <div class="input flex min-w-0 items-center gap-1 pr-1">
      <Combobox.Input
        bind:ref={inputEl}
        id={inputId}
        defaultValue={selectedOption?.label ?? ''}
        class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-[var(--muted-foreground)]"
        {placeholder}
        aria-label={ariaLabel}
        autocomplete="off"
        onfocus={handleComboFocus}
        oninput={handleComboInput}
      />
      {#if loading}<Loader2 size={14} class="text-muted-foreground shrink-0 animate-spin" aria-hidden="true" />{/if}
      {#if value && selectedOption}
        <Button variant="secondary" type="button" class="shrink-0 px-1.5" aria-label={`Clear ${ariaLabel.toLowerCase()}`} onclick={clearCombo}>
          <X size={14} />
        </Button>
      {/if}
      <Button variant="secondary" type="button" tabindex={-1} class="shrink-0 px-1.5" aria-label="Show suggestions" onclick={toggleCombo}>
        <ChevronDown size={15} class="text-muted-foreground" aria-hidden="true" />
      </Button>
    </div>
    <Combobox.Portal>
      <Combobox.Content
        side={popSide}
        align="start"
        sideOffset={6}
        avoidCollisions={false}
        collisionPadding={{ top: 12, bottom: 12, left: 12, right: 12 }}
        class="z-50 w-(--bits-combobox-anchor-width) min-w-56 max-w-[92vw] overflow-hidden rounded-xl border border-border bg-card text-foreground shadow-xl outline-none"
      >
        <div class="flex max-h-[min(20rem,var(--bits-combobox-content-available-height,20rem))] flex-col">
          {#if loading && !visibleOptions.length}
            {@render statusRows()}
          {:else if error && !visibleOptions.length}
            {@render statusRows()}
          {:else}
            {#if loading || error}
              <div class="flex items-center gap-2 border-b border-border px-3 py-1.5 text-xs" role="status">
                {#if loading}<Loader2 size={12} class="animate-spin" aria-hidden="true" /><span class="text-muted-foreground">Searching…</span>{/if}
                {#if error}
                  <span class="text-destructive">{error}</span>
                  {#if onRetry}<Button variant="secondary" type="button" class="ml-auto shrink-0 px-2 py-0.5 text-xs" onclick={() => onRetry?.()}>Retry</Button>{/if}
                {/if}
              </div>
            {/if}
            <Combobox.Viewport class="overflow-y-auto p-1 outline-none">
              {#if !visibleOptions.length}
                <div class="text-muted-foreground py-6 text-center text-sm" role="status">{emptyText}</div>
              {:else}
                {#each visibleGroups as group, gi (group.label ?? gi)}
                  {#if group.label}
                    <div class="text-muted-foreground px-2 pt-2 pb-1 text-xs font-semibold">{group.label}</div>
                  {/if}
                  {#each group.items as option (option.id)}
                    <Combobox.Item
                      value={option.id}
                      label={option.label}
                      class="bits-select-item flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm outline-none"
                    >
                      {@render itemInner(option)}
                    </Combobox.Item>
                  {/each}
                {/each}
              {/if}
            </Combobox.Viewport>
          {/if}
        </div>
      </Combobox.Content>
    </Combobox.Portal>
  </Combobox.Root>
{:else}
  <Popover.Root bind:open>
    <div class="input flex min-w-0 items-center gap-1 pr-1">
      <Popover.Trigger
        bind:ref={triggerEl}
        id={inputId}
        class="flex min-w-0 flex-1 items-center justify-between gap-2 text-left"
        aria-label={ariaLabel}
        onclick={() => (popSide = preferredSide(triggerEl))}
      >
        <span class="flex min-w-0 items-center gap-2">
          {#if picked.length}
            <span class="truncate">{picked.length} selected</span>
          {:else}
            <span class="text-muted-foreground truncate">{placeholder}</span>
          {/if}
        </span>
        <ChevronDown size={15} class="text-muted-foreground shrink-0" aria-hidden="true" />
      </Popover.Trigger>
      {#if loading}<Loader2 size={14} class="text-muted-foreground shrink-0 animate-spin" aria-hidden="true" />{/if}
    </div>
    <Popover.Portal>
      <Popover.Content
        side={popSide}
        align="start"
        sideOffset={6}
        avoidCollisions={false}
        collisionPadding={{ top: 12, bottom: 12, left: 12, right: 12 }}
        class="z-50 w-(--bits-floating-anchor-width) min-w-56 max-w-[92vw] overflow-hidden rounded-xl border border-border bg-card text-foreground shadow-xl outline-none"
      >
        <Command.Root shouldFilter={!asyncSearch} loop disableInitialScroll class="flex flex-col">
          <div class="flex h-10 items-center gap-2 border-b border-border px-3">
            <Search size={16} class="text-muted-foreground shrink-0" aria-hidden="true" />
            <Command.Input
              bind:value={query}
              ref={inputEl}
              class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-[var(--muted-foreground)]"
              {placeholder}
              aria-label={ariaLabel}
              autocomplete="off"
              oninput={(e) => handleInput((e.currentTarget as HTMLInputElement).value)}
            />
            {#if loading}<Loader2 size={14} class="text-muted-foreground shrink-0 animate-spin" aria-hidden="true" />{/if}
          </div>
          <Command.List class="max-h-[min(20rem,var(--bits-floating-available-height,20rem))] overflow-y-auto p-1 outline-none">
            {#if loading && !options.length}
              <div class="flex items-center justify-center gap-2 py-6 text-sm" role="status">
                <Loader2 size={16} class="animate-spin" aria-hidden="true" />
                <span class="text-muted-foreground">Searching…</span>
              </div>
            {:else if error && !options.length}
              {@render statusRows()}
            {:else}
              {#if error}
                <div class="flex items-center justify-center gap-2 px-3 py-2 text-sm" role="alert">
                  <span class="text-destructive">{error}</span>
                  {#if onRetry}<Button variant="secondary" type="button" class="shrink-0 px-2 py-0.5 text-xs" onclick={() => onRetry?.()}>Retry</Button>{/if}
                </div>
              {/if}
              <Command.Empty class="text-muted-foreground py-6 text-center text-sm">{emptyText}</Command.Empty>
              {#each popoverGroups as group, gi (group.label ?? gi)}
                <Command.Group value={group.label ?? `group-${gi}`}>
                  {#if group.label}
                    <Command.GroupHeading class="text-muted-foreground px-2 pt-2 pb-1 text-xs font-semibold">{group.label}</Command.GroupHeading>
                  {/if}
                  <Command.GroupItems>
                    {#each group.items as option (option.id)}
                      <Command.Item
                        value={`${option.id} ${option.label} ${option.detail ?? ''}`}
                        keywords={option.keywords ?? []}
                        data-checked={isChecked(option.id) || undefined}
                        onSelect={() => pick(option)}
                        class="bits-command-item flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm"
                      >
                        {@render itemInner(option)}
                      </Command.Item>
                    {/each}
                  </Command.GroupItems>
                </Command.Group>
              {/each}
            {/if}
          </Command.List>
        </Command.Root>
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>

  {#if picked.length}
    <div class="mt-2 flex flex-wrap items-center gap-1">
      <span class="text-muted-foreground text-xs">Selected:</span>
      {#each picked as id (id)}
        {@const option = findOption(id)}
        {#if option}
          <button
            type="button"
            class="flex items-center gap-1 rounded-full border border-border px-2 py-0.5 text-xs hover:bg-secondary"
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
{/if}
