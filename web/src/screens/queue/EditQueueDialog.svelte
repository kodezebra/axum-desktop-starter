<script lang="ts">
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Label } from '../../lib/components/ui/label/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import { LoaderCircle, X } from '@lucide/svelte';
  import { focusFirstField } from '../../lib/utils.js';
  import type { QueueEntryView } from '../../lib/api';

  let {
    open = $bindable(false),
    entry = null,
    saving = false,
    onsave,
  }: {
    open?: boolean;
    entry?: QueueEntryView | null;
    saving?: boolean;
    /** Returns true when the save succeeded (dialog closes). */
    onsave: (priority: string, department: string) => Promise<boolean>;
  } = $props();

  let priority = $state('NORMAL');
  let department = $state('');

  // Seed from the entry each time the dialog opens for it.
  let seededFor = '';
  $effect(() => {
    if (open && entry && seededFor !== entry.id) {
      seededFor = entry.id;
      priority = entry.priority;
      department = entry.department;
    }
    if (!open) seededFor = '';
  });

  async function submit() {
    if (await onsave(priority, department)) open = false;
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[88vh] w-[min(92vw,580px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl z-[60]"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{entry ? `Edit queue entry — ${entry.patient_name}` : 'Edit queue entry'}</Dialog.Title>
          <Dialog.Description class="sr-only">{entry ? `Edit queue entry — ${entry.patient_name}` : 'Edit queue entry'}</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (open = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
        <div class="space-y-3">
          <div>
            <Label>Priority</Label>
            <ToggleGroup.Root
              type="single"
              value={priority}
              onValueChange={(v) => {
                if (v) priority = v;
              }}
              aria-label="Queue priority"
              class="flex flex-wrap gap-2"
            >
              {#each [
                { value: 'NORMAL', label: 'Normal' },
                { value: 'URGENT', label: 'Urgent' },
                { value: 'EMERGENCY', label: 'Emergency' },
              ] as opt (opt.value)}
                <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
              {/each}
            </ToggleGroup.Root>
          </div>
          <Field label="Department" forId="qu-edit-department">
            <Input id="qu-edit-department" class="min-h-8" list="qu-dept-list" maxlength={80} bind:value={department} placeholder="General, Dental…" />
          </Field>
        </div>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">
        <div class="flex justify-end gap-2">
          <Button variant="secondary" onclick={() => (open = false)}>Cancel</Button>
          <Button variant="default" onclick={() => void submit()} disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}Save changes</Button>
        </div>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
