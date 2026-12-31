<script lang="ts">
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Label } from '../../lib/components/ui/label/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import { LoaderCircle, X } from '@lucide/svelte';
  import { focusFirstField } from '../../lib/utils.js';

  type PaymentTarget = { invoiceId: string; amount: string; label: string };

  let {
    open = $bindable(false),
    target = $bindable(null),
    method = $bindable('CASH'),
    reference = $bindable(''),
    saving = false,
    onsubmit,
  }: {
    open?: boolean;
    target?: PaymentTarget | null;
    method?: string;
    reference?: string;
    saving?: boolean;
    onsubmit: (ev: SubmitEvent) => void;
  } = $props();
</script>

<Dialog.Root bind:open={open}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[88vh] w-[min(92vw,580px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{target ? `Collect payment — ${target.label}` : 'Collect payment'}</Dialog.Title>
          <Dialog.Description class="sr-only">{target ? `Collect payment — ${target.label}` : 'Collect payment'}</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (open = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  {#if target}
    <form class="space-y-3" onsubmit={onsubmit}>
      <div>
        <Label>Method</Label>
        <ToggleGroup.Root
          type="single"
          value={method}
          onValueChange={(v) => {
            if (v) method = v;
          }}
          aria-label="Payment method"
          class="flex flex-wrap gap-2"
        >
          {#each [
            { value: 'CASH', label: 'Cash' },
            { value: 'MOBILE_MONEY', label: 'MoMo' },
            { value: 'CARD', label: 'Card' },
            { value: 'BANK_TRANSFER', label: 'Bank' },
          ] as opt (opt.value)}
            <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
          {/each}
        </ToggleGroup.Root>
      </div>
      <Field label="Amount UGX" forId="qu-collect-amount" required>
        <Input id="qu-collect-amount" class="min-h-8 text-right font-mono" type="text" inputmode="numeric" required bind:value={target.amount} onfocus={(e) => e.currentTarget.select()} />
      </Field>
      {#if method !== 'CASH'}
        <Field label="Reference" forId="qu-collect-ref" required hint="MoMo / bank transaction reference">
          <Input id="qu-collect-ref" class="min-h-8" required bind:value={reference} />
        </Field>
      {/if}
      <div class="flex gap-2">
        <Button variant="default" class="min-h-8" type="submit" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}Collect payment</Button>
        <Button variant="ghost" class="min-h-8" type="button" onclick={() => { open = false; target = null; }}>Cancel</Button>
      </div>
    </form>
  {/if}
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
