<script lang="ts">
  import { CalendarDate, getLocalTimeZone, parseDate, today, type DateValue } from '@internationalized/date';
  import { CalendarDays, ChevronDown, X } from '@lucide/svelte';
  import * as Calendar from './calendar/index.js';
  import * as Popover from './popover/index.js';
  import { Button, buttonVariants } from './button/index.js';
  import { cn } from '$lib/utils.js';
  import { preferredSide } from '../../pickerUtils';

  let {
    value = $bindable(''),
    onchange,
    label = 'Choose date',
    placeholder = 'Pick a date',
    maxValue,
  }: {
    /** ISO date string (YYYY-MM-DD) or ''. */
    value?: string;
    onchange?: (v: string) => void;
    label?: string;
    placeholder?: string;
    maxValue?: string;
  } = $props();

  let open = $state(false);
  // Prefer opening below; flip above only when <160px remains below.
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let popSide = $state<'bottom' | 'top'>('bottom');
  const ISO = /^\d{4}-\d{2}-\d{2}$/;
  const calValue = $derived<DateValue | undefined>(value && ISO.test(value) ? parseDate(value) : undefined);
  const maxDate = $derived<DateValue | undefined>(maxValue && ISO.test(maxValue) ? parseDate(maxValue) : undefined);

  // The month on screen. Paging month-by-month to a birth year is unusable,
  // so the calendar caption dropdowns drive the placeholder directly.
  let placeholderDate = $state<DateValue>(today(getLocalTimeZone()));
  $effect(() => {
    if (open && calValue) placeholderDate = calValue;
  });

  const years = $derived.by(() => {
    const top = maxDate?.year ?? new Date().getFullYear() + 5;
    return Array.from({ length: 121 }, (_, i) => top - i);
  });

  const display = $derived.by(() => {
    if (!value || !ISO.test(value)) return placeholder;
    const [y, m, d] = value.split('-').map(Number);
    return new Intl.DateTimeFormat('en-GB', { day: '2-digit', month: 'short', year: 'numeric' }).format(new Date(y, m - 1, d));
  });

  function clear() {
    value = '';
    onchange?.('');
  }
</script>

<Popover.Root bind:open>
  <div class="flex items-center gap-1">
    <Popover.Trigger
      bind:ref={triggerEl}
      class={cn(buttonVariants({ variant: 'outline' }), 'w-full flex-1 justify-between font-normal')}
      aria-label={label}
      onclick={() => (popSide = preferredSide(triggerEl))}
    >
      <span class="truncate" class:text-muted-foreground={!value}>{display}</span>
      <span class="flex shrink-0 items-center gap-1">
        <CalendarDays size={15} class="text-muted-foreground" aria-hidden="true" />
        <ChevronDown size={14} class="text-muted-foreground" aria-hidden="true" />
      </span>
    </Popover.Trigger>
    {#if value}
      <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Clear date" onclick={clear}><X size={14} /></Button>
    {/if}
  </div>
  <Popover.Portal>
    <Popover.Content
      class="max-h-[min(22rem,var(--bits-floating-available-height,22rem))] w-auto overflow-y-auto p-3"
      align="start"
      side={popSide}
      avoidCollisions={false}
      sideOffset={6}
      collisionPadding={{ top: 12, bottom: 12, left: 12, right: 12 }}
    >
      <Calendar.Calendar
        type="single"
        value={calValue}
        maxValue={maxDate}
        bind:placeholder={placeholderDate}
        captionLayout="dropdown"
        {years}
        initialFocus
        onValueChange={(v) => {
          if (v) {
            value = v.toString();
            onchange?.(value);
            open = false;
          }
        }}
      />
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
