<script lang="ts">
  import { Calendar, Popover } from 'bits-ui';
  import { CalendarDate, getLocalTimeZone, parseDate, today, type DateValue } from '@internationalized/date';
  import { CalendarDays, ChevronDown, ChevronLeft, ChevronRight, X } from '@lucide/svelte';
  import NativeSelect from './NativeSelect.svelte';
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
  // so jump selects drive the calendar placeholder directly.
  let placeholderDate = $state<DateValue>(today(getLocalTimeZone()));
  $effect(() => {
    if (open && calValue) placeholderDate = calValue;
  });

  const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'].map(
    (label, i) => ({ value: String(i + 1).padStart(2, '0'), label }),
  );
  const years = $derived.by(() => {
    const top = maxDate?.year ?? new Date().getFullYear() + 5;
    const out: { value: string; label: string }[] = [];
    for (let y = top; y >= top - 120; y--) out.push({ value: String(y), label: String(y) });
    return out;
  });

  function jump(year: number, month: number) {
    const daysInMonth = new Date(year, month, 0).getDate();
    placeholderDate = new CalendarDate(year, month, Math.min(placeholderDate.day, daysInMonth));
  }

  const display = $derived.by(() => {
    if (!value || !ISO.test(value)) return placeholder;
    const [y, m, d] = value.split('-').map(Number);
    return new Intl.DateTimeFormat('en-GB', { day: '2-digit', month: 'short', year: 'numeric' }).format(new Date(y, m - 1, d));
  });

  function clear(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    value = '';
    onchange?.('');
  }
</script>

<Popover.Root bind:open>
  <div class="input flex items-center gap-1 pr-1">
    <Popover.Trigger bind:ref={triggerEl} class="flex min-w-0 flex-1 items-center justify-between gap-2 text-left" aria-label={label} onclick={() => (popSide = preferredSide(triggerEl))}>
      <span class="truncate" class:muted={!value}>{display}</span>
      <span class="flex shrink-0 items-center gap-1">
        <CalendarDays size={15} class="muted" aria-hidden="true" />
        <ChevronDown size={14} class="muted" aria-hidden="true" />
      </span>
    </Popover.Trigger>
    {#if value}
      <button type="button" class="btn shrink-0 px-1.5" aria-label="Clear date" onclick={clear}><X size={14} /></button>
    {/if}
  </div>
  <Popover.Portal>
    <Popover.Content class="menu-content max-h-[min(22rem,var(--bits-floating-available-height,22rem))] w-auto overflow-y-auto p-3" align="start" side={popSide} avoidCollisions={false} sideOffset={6} collisionPadding={{ top: 12, bottom: 12, left: 12, right: 12 }}>
      <div class="mb-2 flex gap-2">
        <NativeSelect ariaLabel="Jump to month" options={MONTHS} value={String(placeholderDate.month).padStart(2, '0')} onchange={(v) => jump(placeholderDate.year, Number(v))} />
        <NativeSelect ariaLabel="Jump to year" options={years} value={String(placeholderDate.year)} onchange={(v) => jump(Number(v), placeholderDate.month)} />
      </div>
      <Calendar.Root
        type="single"
        value={calValue}
        maxValue={maxDate}
        bind:placeholder={placeholderDate}
        initialFocus
        weekdayFormat="short"
        class="bits-calendar"
        onValueChange={(v) => {
          if (v) {
            value = v.toString();
            onchange?.(value);
            open = false;
          }
        }}
      >
        {#snippet children({ months, weekdays })}
          {#each months as month (month.value.toString())}
            <Calendar.Header class="flex items-center justify-between pb-1">
              <Calendar.PrevButton class="btn px-2" aria-label="Previous month"><ChevronLeft size={16} /></Calendar.PrevButton>
              <Calendar.Heading class="text-sm font-semibold" />
              <Calendar.NextButton class="btn px-2" aria-label="Next month"><ChevronRight size={16} /></Calendar.NextButton>
            </Calendar.Header>
            <Calendar.Grid class="w-full">
              <Calendar.GridHead>
                <Calendar.GridRow>
                  {#each weekdays as day (day)}
                    <Calendar.HeadCell class="muted pb-1 text-[11px] font-semibold">{day}</Calendar.HeadCell>
                  {/each}
                </Calendar.GridRow>
              </Calendar.GridHead>
              <Calendar.GridBody>
                {#each month.weeks as week}
                  <Calendar.GridRow>
                    {#each week as date (date.toString())}
                      <Calendar.Cell {date} month={month.value}>
                        <Calendar.Day />
                      </Calendar.Cell>
                    {/each}
                  </Calendar.GridRow>
                {/each}
              </Calendar.GridBody>
            </Calendar.Grid>
          {/each}
        {/snippet}
      </Calendar.Root>
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
