<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import { Textarea } from '../../lib/components/ui/textarea/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import { LoaderCircle, Plus, Settings as SettingsIcon } from '@lucide/svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';
  import {
    addDiagnosis,
    createClinicalNote,
    listDiagnosisCatalogue,
    listNotePhrases,
    removeDiagnosis,
    signClinicalNote,
    updateClinicalNote,
    fmtDate,
    type ClinicalNote,
    type DiagnosisCatalogueEntry,
    type EncounterDetail,
  } from '../../lib/api';
  import { createPickerSearch } from '../../lib/pickerSearch.svelte';
  import { buildPhraseMap, expandPhraseToken } from '../../lib/phrases';
  import { badgeVariant } from '../../lib/statusBadge.js';
  import { showToast, store } from '../../lib/store.svelte';

  let {
    detail,
    latestVitalsText = '',
    signingNote = $bindable(false),
    onOpenSection,
    onPrintNote,
  }: {
    detail: EncounterDetail;
    latestVitalsText?: string;
    signingNote?: boolean;
    onOpenSection: (section: 'note' | 'lab' | 'rx' | 'review') => void;
    onPrintNote: (n: ClinicalNote) => void;
  } = $props();

  const qc = useQueryClient();
  async function reloadDetail(id: string) {
    await qc.invalidateQueries({ queryKey: ['encounter-detail', id] });
  }
  const readOnly = $derived(detail.encounter.status !== 'IN_PROGRESS');
  let draftsLoadedFor = $state('');
  $effect(() => {
    const id = detail.encounter.id;
    if (id && draftsLoadedFor !== id) loadSoapDraft(id);
  });

  // Diagnosis catalogue typeahead: shared debounced query search, inert below 2 chars.
  const catalogueSearch = createPickerSearch<DiagnosisCatalogueEntry>(
    'diagnosis-catalogue-search',
    (q) => listDiagnosisCatalogue(q),
    150,
    { minLength: 2 },
  );
  const catalogueHits = $derived(catalogueSearch.results);
  const blankNote = () => ({
    chief_complaint: '',
    hpc: '',
    ros: '',
    exam_general: '',
    exam_local: '',
    assessment: '',
    plan: '',
  });
  type NoteForm = ReturnType<typeof blankNote>;
  // Compose structured sections into legacy subjective/objective so old
  // readers/exports keep working. Only filled sections are included.
  function composeNote(n: NoteForm) {
    const parts = (rows: [string, string][]) =>
      rows.filter(([, v]) => v.trim()).map(([label, v]) => `${label}:\n${v.trim()}`).join('\n\n');
    const subjective = parts([["Chief complaint", n.chief_complaint], ['History of presenting complaint (HPC)', n.hpc], ['Review of systems (ROS)', n.ros]]);
    const objective = parts([['General examination', n.exam_general], ['Local examination', n.exam_local]]);
    return { ...n, subjective, objective };
  }
  // Load a saved note into the form: prefer structured fields; fall back to
  // the legacy composed text so old notes remain editable/printable.
  function noteToForm(n: ClinicalNote): NoteForm {
    const hasStructured = [n.chief_complaint, n.hpc, n.ros, n.exam_general, n.exam_local].some((v) => (v ?? '').trim());
    if (hasStructured) {
      return {
        chief_complaint: n.chief_complaint ?? '',
        hpc: n.hpc ?? '',
        ros: n.ros ?? '',
        exam_general: n.exam_general ?? '',
        exam_local: n.exam_local ?? '',
        assessment: n.assessment ?? '',
        plan: n.plan ?? '',
      };
    }
    return {
      chief_complaint: '',
      hpc: n.subjective ?? '',
      ros: '',
      exam_general: n.objective ?? '',
      exam_local: '',
      assessment: n.assessment ?? '',
      plan: n.plan ?? '',
    };
  }
  let savingNote = $state(false);
  let note = $state<NoteForm>(blankNote());
  let editingNoteId = $state('');
  let noteBackup = $state<NoteForm | null>(null);
  let draftSavedAt = $state('');
  let allNotesShown = $state(false);
  const noteDirty = $derived(Boolean(note.chief_complaint || note.hpc || note.ros || note.exam_general || note.exam_local || note.assessment || note.plan));
  let diagnosis = $state({ icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' });
  const diagnosisMutation = createMutation(() => ({
    mutationFn: (input: Parameters<typeof addDiagnosis>[1]) =>
      addDiagnosis(store.encounterId, input),
  }));
  let diagRemoveConfirmOpen = $state(false);
  let diagRemoveTarget = $state<null | { id: string; description: string; icd10_code: string | null }>(null);
  function startEditNote(n: ClinicalNote) {
    // Preserve any in-progress new-note draft while editing a saved note.
    if (!editingNoteId && noteDirty) noteBackup = { ...note };
    editingNoteId = n.id;
    note = noteToForm(n);
  }

  function cancelEditNote() {
    editingNoteId = '';
    note = noteBackup ?? blankNote();
    noteBackup = null;
  }

  async function submitNote(ev: SubmitEvent | null, signAfter = false) {
    ev?.preventDefault();
    if (!store.encounterId || savingNote) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    savingNote = true;
    const wasEditing = Boolean(editingNoteId);
    try {
      const base = {
        ...note,
        assessment: note.assessment.trim()
          ? note.assessment
          : (detail?.diagnoses.map((d) => d.description).join('\n') ?? ''),
      };
      const payload = composeNote(base);
      let noteId: string;
      if (editingNoteId) {
        noteId = editingNoteId;
        await updateClinicalNote(noteId, payload);
        editingNoteId = '';
        note = noteBackup ?? blankNote();
        noteBackup = null;
      } else {
        const created = await createClinicalNote(store.encounterId, payload);
        noteId = created.id;
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        note = blankNote();
      }
      if (signAfter) {
        await signClinicalNote(noteId);
        showToast('Note signed');
        await reloadDetail(store.encounterId);
        onOpenSection('lab');
        return;
      }
      showToast(wasEditing ? 'Note updated' : 'Note added');
      await reloadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Note failed', 'err');
    } finally {
      savingNote = false;
    }
  }

  let diagHighlight = $state(0);
  let lastPickedText = $state('');

  function searchCatalogue(q: string) {
    catalogueSearch.search(q);
  }

  // Arrow-key highlight restarts at the first hit of each new result set.
  let lastCatalogueHits: DiagnosisCatalogueEntry[] | null = null;
  $effect(() => {
    if (catalogueHits !== lastCatalogueHits) {
      lastCatalogueHits = catalogueHits;
      diagHighlight = 0;
    }
  });

  async function addDiagnosisEntry(entry: {
    icd10_code: string | null;
    description: string;
    diagnosis_type: string | null;
    catalogue_id: string | null;
  }) {
    if (!store.encounterId) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    const text = entry.description.trim();
    if (!text) return;
    try {
      await diagnosisMutation.mutateAsync({
        icd10_code: entry.icd10_code,
        description: text,
        diagnosis_type: entry.diagnosis_type || 'PROVISIONAL',
        catalogue_id: entry.catalogue_id,
        save_to_catalogue: false,
        category: null,
      });
      showToast('Diagnosis added');
      diagnosis = { icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' };
      catalogueSearch.invalidate();
      await reloadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Diagnosis failed', 'err');
    }
  }

  function pickCatalogue(h: DiagnosisCatalogueEntry) {
    void addDiagnosisEntry({
      icd10_code: h.icd10_code ?? null,
      description: h.description,
      diagnosis_type: 'PROVISIONAL',
      catalogue_id: h.id,
    });
  }

  function onDiagKeydown(e: KeyboardEvent) {
    const hits = catalogueHits.slice(0, 8);
    if (e.key === 'ArrowDown' && hits.length) {
      e.preventDefault();
      diagHighlight = Math.min(diagHighlight + 1, hits.length - 1);
    } else if (e.key === 'ArrowUp' && hits.length) {
      e.preventDefault();
      diagHighlight = Math.max(diagHighlight - 1, 0);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (hits[diagHighlight]) {
        pickCatalogue(hits[diagHighlight]);
      } else if (diagnosis.description.trim()) {
        void submitDiagnosis();
      }
    } else if (e.key === 'Escape') {
      catalogueSearch.invalidate();
    }
  }

  // --- Note insert helpers: chips, insert-only ---
  const COMPLAINT_CHIPS = ['Fever', 'Headache', 'Cough', 'Body weakness', 'Vomiting', 'Abdominal pain', 'No appetite'];
  const PLAN_CHIPS = ['Continue current medication', 'Review in 3 days', 'Return if worsening', 'Rest and fluids'];
  const phrasesQuery = createQuery(() => ({
    queryKey: ['note-phrases', store.user?.user_id ?? ''],
    queryFn: () => listNotePhrases(),
    enabled: !!store.user?.user_id,
    staleTime: 120_000,
  }));
  const personalPhrases = $derived(phrasesQuery.data ?? []);
  const phraseMap = $derived(buildPhraseMap(personalPhrases));

  type NoteField = keyof NoteForm;

  function onNoteKeydown(e: KeyboardEvent, field: NoteField) {
    if (e.key !== ' ' && e.key !== 'Enter') return;
    const el = e.currentTarget as HTMLTextAreaElement;
    const pos = el.selectionStart ?? (note[field] as string).length;
    const res = expandPhraseToken(note[field] as string, pos, phraseMap);
    if (!res) return;
    e.preventDefault();
    let text = res.text;
    let cursor = res.cursor;
    if (e.key === ' ') {
      text = text.slice(0, cursor) + ' ' + text.slice(cursor);
      cursor += 1;
    }
    note = { ...note, [field]: text };
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(cursor, cursor);
    });
  }

  function appendNote(field: NoteField, text: string) {
    const cur = (note[field] as string) ?? '';
    const el = document.getElementById(`co-${field}`) as HTMLTextAreaElement | null;
    const pos = el?.selectionStart ?? cur.length;
    const before = cur.slice(0, pos);
    const after = cur.slice(pos);
    const listField = field === 'chief_complaint' || field === 'hpc' || field === 'assessment';
    const joinBefore = !before || /\s$/.test(before) ? '' : /[,.;]$/.test(before) ? ' ' : listField ? ', ' : '\n';
    const joinAfter = after && !/^\s/.test(after) ? ' ' : '';
    const inserted = joinBefore + text + joinAfter;
    note = { ...note, [field]: before + inserted + after };
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(pos + inserted.length, pos + inserted.length);
    });
  }

  function canRemoveDiagnosis(d: { catalogue_id: string | null; diagnosis_type: string }) {
    return d.catalogue_id == null && d.diagnosis_type === 'PROVISIONAL';
  }

  async function confirmRemoveDiagnosis() {
    if (!store.encounterId || !diagRemoveTarget) return;
    try {
      await removeDiagnosis(store.encounterId, diagRemoveTarget.id);
      diagRemoveTarget = null;
      await reloadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Remove failed', 'err');
    }
  }

  async function submitDiagnosis() {
    await addDiagnosisEntry({
      icd10_code: diagnosis.icd10_code.trim() || null,
      description: diagnosis.description,
      diagnosis_type: diagnosis.diagnosis_type || 'PROVISIONAL',
      catalogue_id: diagnosis.catalogue_id || null,
    });
  }

  function loadSoapDraft(id: string) {
    draftsLoadedFor = id;
    try {
      const raw = localStorage.getItem(`soap-draft-${id}`);
      if (raw && !editingNoteId) {
        const parsed = JSON.parse(raw) as Record<string, string>;
        // Migrate old SOAP-shaped drafts into the structured form.
        if ('subjective' in parsed && !('chief_complaint' in parsed)) {
          note = { ...blankNote(), hpc: parsed.subjective ?? '', exam_general: parsed.objective ?? '', assessment: parsed.assessment ?? '', plan: parsed.plan ?? '' };
        } else {
          const restored = { ...blankNote(), ...parsed } as NoteForm;
          // Drafts saved before the hpi → hpc rename carry the old key.
          const legacyHpc = (parsed as { hpi?: string }).hpi;
          if (legacyHpc && !restored.hpc) restored.hpc = legacyHpc;
          note = restored;
        }
      }
    } catch {
      // ignore corrupt draft
    }
  }
  $effect(() => {
    // Autosave the in-progress note draft per encounter.
    if (store.encounterId && !editingNoteId && draftsLoadedFor === store.encounterId) {
      if (!noteDirty) {
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        draftSavedAt = '';
      } else {
        localStorage.setItem(`soap-draft-${store.encounterId}`, JSON.stringify(note));
        draftSavedAt = new Date().toLocaleTimeString();
      }
    }
  });
  let prefilledFor = '';
  $effect(() => {
    const d = detail;
    const encId = d?.encounter.id;
    if (!d || !encId || prefilledFor === encId || editingNoteId) return;
    prefilledFor = encId;
    const patch: Partial<NoteForm> = {};
    if (!note.chief_complaint && !note.hpc && d.triage_complaint) patch.chief_complaint = d.triage_complaint;
    if (!note.exam_general && latestVitalsText) patch.exam_general = latestVitalsText;
    if (!note.assessment && d.diagnoses.length) {
      patch.assessment = d.diagnoses.map((x) => x.description).join('\n');
    }
    if (Object.keys(patch).length) note = { ...note, ...patch };
  });
</script>

      <Card class="gap-0 p-4">
        <h4 class="mb-2 font-semibold">Clinical note {editingNoteId ? '(editing)' : ''}</h4>
        <div class="mb-2 rounded-lg border border-border bg-secondary px-3 py-2 text-xs">
          {#if latestVitalsText}<span class="text-muted-foreground">Triage vitals:</span> {latestVitalsText}{:else}<span class="text-muted-foreground">No vitals recorded at triage.</span>{/if}
        </div>
        <details class="mb-2">
          <summary class="text-muted-foreground cursor-pointer list-none text-xs underline decoration-dotted underline-offset-4">Phrase shortcuts (.code + space)</summary>
          <ul class="mt-1 max-h-40 space-y-0.5 overflow-y-auto text-xs">
            {#each [...phraseMap.entries()].sort(([a], [b]) => a.localeCompare(b)) as [abbr, expansion] (abbr)}
              <li><span class="font-mono font-semibold">.{abbr}</span> <span class="text-muted-foreground">— {expansion.length > 90 ? `${expansion.slice(0, 90)}…` : expansion}</span>{#if personalPhrases.some((x) => x.abbreviation === abbr)} <span class="text-accent-foreground">· yours</span>{/if}</li>
            {/each}
          </ul>
        </details>
        {#if editingNoteId}
          <p class="text-muted-foreground mb-2 text-xs">Editing a saved note — changes are not autosaved. Save or cancel to return to a draft.</p>
        {:else if noteDirty}
          <p class="text-muted-foreground mb-2 text-xs">Draft saved locally{draftSavedAt ? ` · ${draftSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
        {#if !readOnly}
        <form class="space-y-3" onsubmit={(e) => void submitNote(e, (e.submitter as HTMLButtonElement | null)?.value === 'sign')} onkeydown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); void submitNote(null, true); } }}>
          <Field label="Pt's complaints (Chief complaint)" forId="co-chief_complaint" hint="Tap a chip or type .code + space.">
            <Textarea id="co-chief_complaint" class="min-h-8" rows={2} placeholder="Main complaint(s) and duration…" bind:value={note.chief_complaint} onkeydown={(e) => onNoteKeydown(e, 'chief_complaint')} />
            <div class="mt-1 flex flex-wrap gap-1">
              {#each COMPLAINT_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => appendNote('chief_complaint', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <Field label="History of presenting complaint (HPC)" forId="co-hpc">
            <Textarea id="co-hpc" class="min-h-8" rows={3} placeholder="Onset, course, severity, associated symptoms, what helps or worsens…" bind:value={note.hpc} onkeydown={(e) => onNoteKeydown(e, 'hpc')} />
          </Field>
          <Field label="Review of other systems (ROS)" forId="co-ros">
            <Textarea id="co-ros" class="min-h-8" rows={2} placeholder="Relevant positives/negatives from other systems…" bind:value={note.ros} onkeydown={(e) => onNoteKeydown(e, 'ros')} />
          </Field>

          <div class="space-y-2 rounded-lg border border-border px-3 py-2.5">
            <p class="text-sm font-semibold">On examination</p>
            <Field label="General" forId="co-exam_general">
              <Textarea id="co-exam_general" class="min-h-8" rows={2} placeholder="General appearance, vitals, condition…" bind:value={note.exam_general} onkeydown={(e) => onNoteKeydown(e, 'exam_general')} />
              <div class="mt-1">
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary disabled:opacity-50" disabled={!latestVitalsText} onclick={() => appendNote('exam_general', latestVitalsText)}>Insert latest vitals</button>
              </div>
            </Field>
            <Field label="Local examination" forId="co-exam_local">
              <Textarea id="co-exam_local" class="min-h-8" rows={2} placeholder="System/local findings…" bind:value={note.exam_local} onkeydown={(e) => onNoteKeydown(e, 'exam_local')} />
            </Field>
          </div>

          <div class="space-y-2 rounded-lg border border-border px-3 py-2.5">
            <div class="flex items-center justify-between gap-2">
              <span class="text-sm font-semibold">Diagnosis</span>
              {#if !detail.diagnoses.length}<span class="text-muted-foreground text-xs">None recorded yet</span>{/if}
            </div>
            {#if detail.diagnoses.length}
              <div class="flex flex-wrap gap-1.5">
                {#each detail.diagnoses as d (d.id)}
                  <span class="inline-flex items-center gap-1.5 rounded-full border border-border bg-secondary px-2.5 py-1 text-xs">
                    <span class="font-medium">{d.description}</span>
                    <button
                      type="button"
                      class="text-muted-foreground hover:text-foreground cursor-pointer"
                      aria-label={`Remove ${d.description}`}
                      onclick={() => { diagRemoveTarget = { id: d.id, description: d.description, icd10_code: d.icd10_code }; diagRemoveConfirmOpen = true; }}
                      >×</button>
                  </span>
                {/each}
              </div>
            {/if}
            <div class="flex flex-wrap items-center gap-2">
              <Input
                id="co-description"
                class="min-h-8 min-w-[200px] flex-1"
                bind:value={diagnosis.description}
                placeholder="Search diagnosis or type custom (Enter to add)…"
                aria-label="Diagnosis"
                oninput={() => { if (diagnosis.catalogue_id && diagnosis.description !== lastPickedText) diagnosis.catalogue_id = ''; searchCatalogue(diagnosis.description); }}
                onkeydown={onDiagKeydown}
              />
              {#if diagnosis.description.trim()}
                <Button variant="secondary" size="sm" type="button" onclick={() => void submitDiagnosis()}>
                  <Plus size={14} aria-hidden="true" /> Add
                </Button>
              {/if}
            </div>
            {#if catalogueSearch.loading}
              <p class="text-muted-foreground text-xs" role="status">Searching catalogue…</p>
            {:else if catalogueSearch.error}
              <p class="flex flex-wrap items-center gap-2 text-xs text-destructive" role="alert">{catalogueSearch.error} <Button size="sm" variant="ghost" onclick={() => catalogueSearch.retry()}>Retry</Button></p>
            {:else if diagnosis.description.trim().length >= 2 && !catalogueHits.length}
              <p class="text-muted-foreground text-xs">No catalogue match — press Enter or click Add to save as typed.</p>
            {/if}
            {#if catalogueHits.length}
              <div class="max-h-40 overflow-auto rounded-lg border border-border" role="listbox" aria-label="Diagnosis catalogue">
                {#each catalogueHits.slice(0, 8) as h, i (h.id)}
                  <button type="button" class="block min-h-8 w-full px-3 py-2 text-left text-sm hover:opacity-80 {i === diagHighlight ? 'bg-accent' : ''}" onmouseenter={() => (diagHighlight = i)} onclick={() => pickCatalogue(h)}>
                    <span class="font-medium">{h.description}</span> <span class="text-muted-foreground text-xs">{h.category}</span>
                  </button>
                {/each}
              </div>
            {/if}
            <Field label="Clinical impression / notes (optional)" forId="co-assessment">
              <Textarea id="co-assessment" class="min-h-8" rows={2} placeholder="Optional reasoning or differentials beyond the diagnoses above…" bind:value={note.assessment} onkeydown={(e) => onNoteKeydown(e, 'assessment')} />
            </Field>
          </div>

          <Field label="Plan (start treatment)" forId="co-plan">
            <Textarea id="co-plan" class="min-h-8" rows={2} placeholder="Treatment, tests ordered, follow-up and safety-net advice…" bind:value={note.plan} onkeydown={(e) => onNoteKeydown(e, 'plan')} />
            <div class="mt-1 flex flex-wrap gap-1">
              {#each PLAN_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => appendNote('plan', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <div class="flex flex-wrap items-center gap-2">
            
            <Button type="submit" value="sign" variant="default" disabled={savingNote} aria-busy={savingNote || undefined}>{#if savingNote}<LoaderCircle class="animate-spin" />{/if}Sign note</Button>
            <span class="text-muted-foreground text-xs">Ctrl+Enter signs</span>
            {#if editingNoteId}<Button variant="secondary" type="button" onclick={cancelEditNote}>Cancel edit</Button>{/if}
          </div>
        </form>
        {:else}
          <p class="text-muted-foreground text-sm" role="status">Encounter closed — notes are read-only.</p>
          {#if detail.diagnoses.length}
            <div class="mt-2 flex flex-wrap gap-1.5">
              {#each detail.diagnoses as d (d.id)}
                <span class="inline-flex items-center rounded-full border border-border bg-secondary px-2.5 py-1 text-xs font-medium">{d.description}</span>
              {/each}
            </div>
          {/if}
        {/if}
        {#each (allNotesShown ? detail.notes : detail.notes.slice(-1)) as n (n.id)}
          {@const structured = [n.chief_complaint, n.hpc, n.ros, n.exam_general, n.exam_local].some((v) => (v ?? '').trim())}
          <div class="mt-3 border-t pt-2 border-border">
            <div class="flex flex-wrap items-center gap-2 text-sm">
              <Badge variant={badgeVariant(n.status)}>{n.status}</Badge>
              <span class="text-muted-foreground">{fmtDate(n.created_at)}</span>
              <Button variant="ghost" class="ml-auto min-h-7 px-2 text-xs" onclick={() => void onPrintNote(n)}>Print</Button>
            </div>
            {#if structured}
              {#if n.chief_complaint}<p class="text-sm whitespace-pre-wrap"><strong>Chief complaint:</strong> {n.chief_complaint}</p>{/if}
              {#if n.hpc}<p class="text-sm whitespace-pre-wrap"><strong>HPC:</strong> {n.hpc}</p>{/if}
              {#if n.ros}<p class="text-sm whitespace-pre-wrap"><strong>ROS:</strong> {n.ros}</p>{/if}
              {#if n.exam_general || n.exam_local}
                <p class="text-sm font-semibold mt-1">On examination</p>
                {#if n.exam_general}<p class="text-sm whitespace-pre-wrap"><strong>General:</strong> {n.exam_general}</p>{/if}
                {#if n.exam_local}<p class="text-sm whitespace-pre-wrap"><strong>Local:</strong> {n.exam_local}</p>{/if}
              {/if}
            {:else}
              {#if n.subjective}<p class="text-sm whitespace-pre-wrap"><strong>History / complaints:</strong> {n.subjective}</p>{/if}
              {#if n.objective}<p class="text-sm whitespace-pre-wrap"><strong>Examination:</strong> {n.objective}</p>{/if}
            {/if}
            {#if n.assessment}<p class="text-sm whitespace-pre-wrap"><strong>Impression:</strong> {n.assessment}</p>{/if}
            {#if n.plan}<p class="text-sm whitespace-pre-wrap"><strong>Plan:</strong> {n.plan}</p>{/if}
            {#if n.status !== 'SIGNED' && !readOnly}
              <div class="mt-1 flex gap-2">
                <Button variant="secondary" class="min-h-8" onclick={() => startEditNote(n)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button>
                <Button variant="default" class="min-h-8" onclick={async () => { try { await signClinicalNote(n.id); showToast('Note signed'); await reloadDetail(store.encounterId); } catch (e) { showToast(e instanceof Error ? e.message : 'Sign failed', 'err'); } }}>Sign</Button>
              </div>
            {/if}
          </div>
        {/each}
        {#if detail.notes.length > 1}
          <button type="button" class="text-muted-foreground mt-2 text-xs underline" onclick={() => (allNotesShown = !allNotesShown)}>
            {allNotesShown ? 'Show latest only' : `Show all ${detail.notes.length} notes`}
          </button>
        {/if}
      </Card>
  <AlertDialog.Root bind:open={diagRemoveConfirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Remove diagnosis?</AlertDialog.Title>
          <AlertDialog.Description>Remove provisional diagnosis "{diagRemoveTarget?.description ?? ''}"?</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              void confirmRemoveDiagnosis();
              diagRemoveConfirmOpen = false;
            }}>Remove</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
