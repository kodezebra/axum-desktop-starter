<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import { LoaderCircle, Plus, X } from '@lucide/svelte';
  import { badgeVariant } from '../../lib/statusBadge.js';
  import type { AppointmentView } from '../../lib/api';

  let {
    appointments,
    loaded = false,
    pendingKey = '',
    busy = false,
    onBook,
    onCheckIn,
    onCancel,
  }: {
    appointments: AppointmentView[];
    loaded?: boolean;
    pendingKey?: string;
    busy?: boolean;
    onBook: () => void;
    onCheckIn: (a: AppointmentView) => void;
    onCancel: (a: AppointmentView) => void;
  } = $props();

  let searchRef2 = $state<HTMLInputElement | null>(null);
  let apptFilter = $state('upcoming');
  let apptSearch = $state('');
  let confirmApptId = $state('');
  const filteredAppointments = $derived.by(() => {
    const q = apptSearch.trim().toLowerCase();
    return appointments.filter(
      (a) =>
        (apptFilter === 'all' ? true : apptFilter === 'upcoming' ? a.status === 'BOOKED' : a.status !== 'BOOKED') &&
        (!q || `${a.patient_name} ${a.patient_number}`.toLowerCase().includes(q)),
    );
  });
</script>

  <Card class="gap-0 p-4">
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h2 class="font-semibold">Appointments</h2>
      <span class="text-muted-foreground text-sm">{filteredAppointments.length} shown</span>
      <div class="relative ml-auto flex w-full items-center sm:w-64">
          <Input bind:ref={searchRef2} bind:value={apptSearch} class="min-h-8 pr-8" placeholder="Search patient…" aria-label="Search appointments" />
          {#if apptSearch}
            <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear appointment search" title="Clear appointment search" onclick={() => { apptSearch = ''; searchRef2?.focus(); }}>
              <X size={14} aria-hidden="true" />
            </button>
          {/if}
        </div>
      <Button variant="default" class="min-h-8" onclick={onBook}><Plus size={14} aria-hidden="true" /> Book appointment</Button>
    </div>
    <div class="mb-3">
      <ToggleGroup.Root
        type="single"
        value={apptFilter}
        onValueChange={(v) => {
          if (v) apptFilter = v;
        }}
        aria-label="Appointment filter"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'upcoming', label: 'Upcoming' },
          { value: 'past', label: 'Past' },
          { value: 'all', label: 'All' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </div>
    <div class="flex flex-col gap-2" aria-label="Appointments">
      {#each filteredAppointments as a (a.id)}
        <div class="flex min-h-[60px] flex-wrap items-center gap-3 rounded-lg border border-border px-4 py-2">
          <div class="min-w-0 flex-1">
            <span class="flex flex-wrap items-center gap-2">
              <span class="font-mono font-semibold">{a.appointment_date}{a.appointment_time ? ` ${a.appointment_time}` : ''}</span>
              <Badge variant={badgeVariant(a.status)}>{a.status}</Badge>
            </span>
            <span class="block truncate font-semibold">{a.patient_name} <span class="text-muted-foreground font-mono text-xs">{a.patient_number}</span></span>
            {#if a.reason}<span class="text-muted-foreground block truncate text-sm">{a.reason}</span>{/if}
          </div>
          {#if a.status === 'BOOKED'}
            {#if confirmApptId === a.id}
              <div class="w-full rounded-lg border border-destructive/50 bg-accent p-2 sm:w-auto">
                <p class="text-sm font-medium">Cancel appointment for {a.patient_name}?</p>
                <div class="mt-2 flex gap-2">
                  <Button variant="secondary" class="min-h-8 flex-1 justify-center" autofocus onclick={() => (confirmApptId = '')}>Keep</Button>
                  <Button class="min-h-8 flex-1 justify-center" variant="destructive" aria-label={`Yes, cancel appointment for ${a.patient_name}`} onclick={() => { confirmApptId = ''; onCancel(a); }} disabled={pendingKey === `appt-cancel:${a.id}`} aria-busy={pendingKey === `appt-cancel:${a.id}` || undefined}>{#if pendingKey === `appt-cancel:${a.id}`}<LoaderCircle class="animate-spin" />{/if}
                    Yes, cancel
                  </Button>
                </div>
              </div>
            {:else}
              <span class="flex shrink-0 gap-2">
                <Button variant="default" class="min-h-8" disabled={(pendingKey === `appt-checkin:${a.id}`) || (busy)} aria-label={`Check in ${a.patient_name}`} onclick={() => onCheckIn(a)} aria-busy={pendingKey === `appt-checkin:${a.id}` || undefined}>{#if pendingKey === `appt-checkin:${a.id}`}<LoaderCircle class="animate-spin" />{/if}Check in</Button>
                <Button variant="destructive" class="min-h-8" disabled={busy} aria-label={`Cancel appointment for ${a.patient_name}`} onclick={() => (confirmApptId = a.id)}>Cancel</Button>
              </span>
            {/if}
          {/if}
        </div>
      {:else}
        {#if !loaded}
          <p class="text-muted-foreground py-6 text-center text-sm">Loading appointments…</p>
        {:else}
          <p class="text-muted-foreground py-6 text-center text-sm">No appointments match this view.</p>
        {/if}
      {/each}
    </div>
  </Card>
