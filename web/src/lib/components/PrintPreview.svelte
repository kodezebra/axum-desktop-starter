<script lang="ts">
  import { Label } from './ui/label/index.js';
  import * as Dialog from './ui/dialog/index.js';
  import { Button } from './ui/button/index.js';
import { LoaderCircle, X } from '@lucide/svelte';
  import * as ToggleGroup from './ui/toggle-group/index.js';
  import { buildPrintDocument, normalizePaper, PRINT_PAPERS, printDocumentWindow, type PrintPaper } from '../printReport';
  import type { FacilityProfile } from '../api';

  /**
   * In-app print preview: renders the exact print document in an
   * iframe so staff can check it before committing paper. Paper
   * format defaults from the facility profile and can be overridden
   * per document kind on this workstation (localStorage).
   */
  let {
    open = $bindable(false),
    title,
    bodyHtml,
    watermark = '',
    docKind,
    facility,
  }: {
    open?: boolean;
    title: string;
    bodyHtml: string;
    watermark?: string;
    docKind: 'invoice' | 'lab';
    facility: FacilityProfile | null;
  } = $props();

  let paper = $state<PrintPaper>('a4');
  let frameEl = $state<HTMLIFrameElement | null>(null);
  let printing = $state(false);
  let wasOpen = false;

  $effect(() => {
    if (open && !wasOpen) {
      const saved = localStorage.getItem(`droryx-print-paper-${docKind}`);
      paper = normalizePaper(saved ?? (docKind === 'invoice' ? facility?.invoice_paper : facility?.lab_paper));
    }
    wasOpen = open;
  });

  const srcdoc = $derived(
    open ? buildPrintDocument(title, bodyHtml, watermark || undefined, paper) : '',
  );

  function onFrameLoad() {
    frameEl?.contentWindow?.addEventListener('afterprint', () => (open = false));
  }

  async function printNow() {
    const win = frameEl?.contentWindow;
    if (!win || printing) return;
    printing = true;
    try {
      await printDocumentWindow(win);
    } finally {
      printing = false;
    }
  }
</script>

{#snippet footer(requestClose: () => void)}
  <div class="flex items-center gap-2">
    <span class="text-muted-foreground hidden text-xs sm:inline">Check the preview, then print — or save as PDF in the print dialog.</span>
    <span class="ml-auto flex gap-2">
      <Button variant="secondary" onclick={requestClose}>Cancel</Button>
      <Button variant="default" onclick={printNow} disabled={printing} aria-busy={printing || undefined}>{#if printing}<LoaderCircle class="animate-spin" />{/if}Print</Button>
    </span>
  </div>
{/snippet}

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[92vh] w-[min(96vw,980px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{title}</Dialog.Title>
          <Dialog.Description class="sr-only">{title}</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (open = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <div class="mb-3 flex flex-wrap items-center gap-2">
    <Label class="mb-0" id="print-paper-label">Paper</Label>
    <ToggleGroup.Root
      type="single"
      size="sm"
      value={paper}
      onValueChange={(v) => {
        if (v) {
          paper = v as typeof paper;
          localStorage.setItem(`droryx-print-paper-${docKind}`, v);
        }
      }}
      aria-label="Paper format"
      class="flex flex-wrap gap-2"
    >
      {#each PRINT_PAPERS.map((p) => ({ value: p.value, label: p.label })) as opt (opt.value)}
        <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
      {/each}
    </ToggleGroup.Root>
  </div>
  <iframe
    bind:this={frameEl}
    title={`${title} preview`}
    {srcdoc}
    onload={onFrameLoad}
    class="h-[62vh] w-full rounded-lg border border-border bg-white"
  ></iframe>

      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render footer(() => (open = false))}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
