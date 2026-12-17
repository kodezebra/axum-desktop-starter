<script lang="ts">
  import { Calendar, Popover } from 'bits-ui';
  import { parseDate, type DateValue } from '@internationalized/date';
  import { CalendarDays, ChevronDown } from 'lucide-svelte';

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
  const ISO = /^\d{4}-\d{2}-\d{2}$/;
  const calValue = $derived<DateValue | undefined>(value && ISO.test(value) ? parseDate(value) : undefined);
  const maxDate = $derived<DateValue | undefined>(maxValue && ISO.test(maxValue) ? parseDate(maxValue) : undefined);
</script>

<Popover.Root bind:open>
  <Popover.Trigger class="input flex w-full items-center justify-between gap-2 text-left" aria-label={label}>
    <span class:muted={!value}>{value || placeholder}</span>
    <span class="flex shrink-0 items-center gap-1">
      <CalendarDays size={15} class="muted" aria-hidden="true" />
      <ChevronDown size={14} class="muted" aria-hidden="true" />
    </span>
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content class="menu-content p-2" align="start" sideOffset={6}>
      <Calendar.Root
        type="single"
        value={calValue}
        maxValue={maxDate}
        weekdayFormat="narrow"
        class="bits-calendar"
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
