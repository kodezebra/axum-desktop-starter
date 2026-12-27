<script lang="ts">
  import Dialog from './ui/Dialog.svelte';
  import { Button } from './ui/button/index.js';
import { LoaderCircle } from '@lucide/svelte';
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

<Dialog bind:open {title} wide>
  <div class="mb-3 flex flex-wrap items-center gap-2">
    <span class="label mb-0" id="print-paper-label">Paper</span>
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

  {#snippet footer(requestClose: () => void)}
    <div class="flex items-center gap-2">
      <span class="muted hidden text-xs sm:inline">Check the preview, then print — or save as PDF in the print dialog.</span>
      <span class="ml-auto flex gap-2">
        <Button variant="secondary" onclick={requestClose}>Cancel</Button>
        <Button variant="default" onclick={printNow} disabled={printing} aria-busy={printing || undefined}>{#if printing}<LoaderCircle class="animate-spin" />{/if}Print</Button>
      </span>
    </div>
  {/snippet}
</Dialog>
