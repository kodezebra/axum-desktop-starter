<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    archivePatient,
    createPatient,
    fmtDate,
    listPatients,
    patientEncounters,
    restorePatient,
    updatePatient,
    uuid,
    type Encounter,
    type Patient,
  } from '../lib/api';
  import { go, roleCan, selectPatient, showToast, store } from '../lib/store.svelte';
  import { patientAge } from '../lib/patientAge';
import { Input } from '../lib/components/ui/input/index.js';
let searchRef = $state<HTMLInputElement | null>(null);
  import { createQuery, keepPreviousData, useQueryClient } from '@tanstack/svelte-query';
  import * as Dialog from '../lib/components/ui/dialog/index.js';
  import { cn, focusFirstField } from '../lib/utils.js';
  let discardOpen = $state(false);
  import { Plus, Settings as SettingsIcon, TriangleAlert, LoaderCircle, X } from '@lucide/svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import * as Select from '../lib/components/ui/select/index.js';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import NameId from '../lib/components/NameId.svelte';
  import { Checkbox } from '../lib/components/ui/checkbox/index.js';

  // Common allergens for the allergies typeahead (free text still allowed;
  // comma-separate multiples, e.g. "Penicillin, Septrin").
  const ALLERGENS = [
    'Penicillin', 'Amoxicillin', 'Ampicillin', 'Benzylpenicillin', 'Cloxacillin', 'Flucloxacillin',
    'Ceftriaxone', 'Cefotaxime', 'Cephalexin', 'Co-trimoxazole (Septrin)', 'Sulphonamides',
    'Metronidazole', 'Ibuprofen', 'Diclofenac', 'Aspirin', 'Naproxen', 'Paracetamol', 'Quinine',
    'Chloroquine', 'Doxycycline', 'Tetracycline', 'Erythromycin', 'Azithromycin', 'Gentamicin',
    'Ciprofloxacin', 'Lignocaine', 'Insulin', 'Contrast dye', 'Latex', 'Peanuts', 'Eggs', 'Milk',
    'Fish', 'Shellfish', 'Soy', 'Wheat', 'Sesame',
  ];

  // Common chronic conditions for the typeahead (free text still allowed).
  const CHRONIC_CONDITIONS = [
    'Hypertension', 'Diabetes mellitus', 'Asthma', 'HIV/AIDS', 'Tuberculosis', 'Epilepsy',
    'Arthritis', 'Heart failure', 'Chronic kidney disease', 'Peptic ulcer', 'Sickle cell disease',
    'Mental illness', 'Thyroid disorder', 'Cancer', 'Stroke (previous)',
  ];

  const qc = useQueryClient();
  let query = $state('');
  let editing = $state<Patient | null>(null);
  let dialogOpen = $state(false);
  let saving = $state(false);
  let showArchived = $state(false);
  let archiveFor = $state<Patient | null>(null);
  let archiveOpen = $state(false);
  let archiving = $state(false);
  const blankForm = () => ({
    first_name: '',
    middle_name: '',
    last_name: '',
    sex: '',
    date_of_birth: '',
    dob_estimated: false,
    phone: '',
    address: '',
    next_of_kin: '',
    next_of_kin_phone: '',
    allergies: '',
    blood_group: '',
    chronic_conditions: '',
  });
  let form = $state(blankForm());
  let initialForm = $state(blankForm());
  let ageYears = $state('');
  let ageMonths = $state('');
  let useAge = $state(false);
  let moreOpen = $state(false);
  const ageFromDob = $derived.by(() => {
    const dob = form.date_of_birth;
    if (!dob) return '';
    const d = new Date(dob);
    if (Number.isNaN(d.getTime())) return '';
    const now = new Date();
    let months = (now.getFullYear() - d.getFullYear()) * 12 + (now.getMonth() - d.getMonth());
    if (now.getDate() < d.getDate()) months -= 1;
    if (months < 0) return '';
    return `${Math.floor(months / 12)} yr ${months % 12} mo`;
  });
  function dobFromAge(years: number, months: number): string {
    const now = new Date();
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    d.setMonth(d.getMonth() - months);
    d.setFullYear(d.getFullYear() - years);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  }
  const isDirty = $derived(JSON.stringify(form) !== JSON.stringify(initialForm));
  const todayLocal = (() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  })();

  function setDobMode(byAge: boolean) {
    useAge = byAge;
    if (byAge) form.date_of_birth = '';
    else {
      ageYears = '';
      ageMonths = '';
    }
  }

  // Allergies/chronic conditions: CommandPicker multi-select (same
  // pattern as the medicine/lab pickers) over the known lists, with
  // a dynamic "Add …" entry for free-text customs. Storage stays a
  // comma-separated string; chips below the picker remove entries.
  const parseList = (s: string | null | undefined) =>
    (s ?? '').split(',').map((t) => t.trim()).filter(Boolean);
  let allergyPicked = $state<string[]>([]);
  let chronicPicked = $state<string[]>([]);
  let allergyQuery = $state('');
  let chronicQuery = $state('');
  function listOptions(known: string[], picked: string[], query: string): CommandOption[] {
    const seen = new Set<string>();
    const out: CommandOption[] = [];
    for (const name of [...known, ...picked]) {
      const key = name.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push({ id: name, label: name });
      }
    }
    const q = query.trim();
    if (q && !seen.has(q.toLowerCase())) {
      out.push({ id: `__add__:${q}`, label: `Add "${q}"` });
    }
    return out;
  }
  const allergyOptions = $derived(listOptions(ALLERGENS, allergyPicked, allergyQuery));
  const chronicOptions = $derived(listOptions(CHRONIC_CONDITIONS, chronicPicked, chronicQuery));
  function onListSelect(pickedRef: () => string[], setPicked: (v: string[]) => void, option: CommandOption) {
    if (option.id.startsWith('__add__:')) {
      const q = option.id.slice('__add__:'.length);
      setPicked([...pickedRef().filter((x) => !x.startsWith('__add__:')), q]);
    }
  }
  $effect(() => {
    form.allergies = allergyPicked.join(', ');
  });
  $effect(() => {
    form.chronic_conditions = chronicPicked.join(', ');
  });

  const opt = (v: string) => (v.trim() ? v.trim() : null);
  const sexLabel = (v: string) => ({ F: 'Female', M: 'Male', U: 'Unknown' } as Record<string, string>)[v] ?? v;

  const patientsQuery = createQuery(() => ({
    queryKey: ['patients', query, showArchived],
    queryFn: () => listPatients(query, showArchived),
    staleTime: 10_000,
    placeholderData: keepPreviousData,
  }));
  const patients = $derived(patientsQuery.data ?? []);
  // Duplicate guard while typing a new patient's name (same search API the
  // patient picker uses — no extra endpoint or schema).
  const nameHint = $derived(
    (form.last_name.trim().length >= 3 ? form.last_name : form.first_name).trim(),
  );
  const duplicateQuery = createQuery(() => ({
    queryKey: ['patients', nameHint, false],
    queryFn: () => listPatients(nameHint),
    enabled: dialogOpen && !editing && nameHint.length >= 3,
    staleTime: 10_000,
  }));
  const possibleDuplicates = $derived((duplicateQuery.data ?? []).slice(0, 3));
  async function load() {
    await qc.invalidateQueries({ queryKey: ['patients'] });
  }

  // Past encounters of the selected patient (shared cache key with
  // EncounterPicker); selecting a patient drives the fetch.
  const encountersQuery = createQuery(() => ({
    queryKey: ['patient-encounters', store.patient?.id ?? ''],
    queryFn: () => patientEncounters(store.patient!.id),
    enabled: !!store.patient?.id,
  }));
  const encounters = $derived(encountersQuery.data ?? []);

  const canQueue = $derived(roleCan(store.user?.role, 'queue'));
  const canConsult = $derived(roleCan(store.user?.role, 'consultation'));

  function queuePatient(p: Patient) {
    selectPatient(p);
    store.walkinOpen = true;
    go('queue');
  }

  function selectForWork(p: Patient) {
    selectPatient(p);
  }

  function startNew() {
    editing = null;
    form = blankForm();
    initialForm = blankForm();
    ageYears = '';
    ageMonths = '';
    useAge = false;
    moreOpen = false;
    allergyPicked = [];
    chronicPicked = [];
    dialogOpen = true;
  }

  function startEdit(p: Patient) {
    editing = p;
    form = {
      first_name: p.first_name,
      middle_name: p.middle_name ?? '',
      last_name: p.last_name,
      sex: p.sex,
      date_of_birth: p.date_of_birth ?? '',
      dob_estimated: p.dob_estimated ?? false,
      phone: p.phone ?? '',
      address: p.address ?? '',
      next_of_kin: p.next_of_kin ?? '',
      next_of_kin_phone: p.next_of_kin_phone ?? '',
      allergies: p.allergies ?? '',
      blood_group: p.blood_group ?? '',
      chronic_conditions: p.chronic_conditions ?? '',
    };
    allergyPicked = parseList(p.allergies);
    chronicPicked = parseList(p.chronic_conditions);
    ageYears = '';
    ageMonths = '';
    useAge = !p.date_of_birth;
    moreOpen = Boolean(p.allergies || p.blood_group || p.chronic_conditions || p.address || p.next_of_kin || p.next_of_kin_phone);
    initialForm = { ...form, allergies: allergyPicked.join(', '), chronic_conditions: chronicPicked.join(', ') };
    dialogOpen = true;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    // DOB wins when given; otherwise a stated age becomes an estimated
    // date of birth so every age-dependent screen keeps working.
    let dateOfBirth = opt(form.date_of_birth);
    let dobEstimated = false;
    if (!dateOfBirth) {
      const years = Number(ageYears) || 0;
      const months = Number(ageMonths) || 0;
      if (years > 0 || months > 0) {
        dateOfBirth = dobFromAge(years, months);
        dobEstimated = true;
      }
    } else if (form.dob_estimated && editing?.date_of_birth === dateOfBirth) {
      // Unchanged estimated date stays estimated; a newly picked one is exact.
      dobEstimated = true;
    }
    const input = {
      first_name: form.first_name,
      middle_name: opt(form.middle_name),
      last_name: form.last_name,
      sex: form.sex,
      date_of_birth: dateOfBirth,
      dob_estimated: dobEstimated,
      phone: opt(form.phone),
      address: opt(form.address),
      next_of_kin: opt(form.next_of_kin),
      next_of_kin_phone: opt(form.next_of_kin_phone),
      allergies: opt(form.allergies),
      blood_group: opt(form.blood_group),
      chronic_conditions: opt(form.chronic_conditions),
      billing_account_id: null,
    };
    saving = true;
    try {
      if (editing) {
        const updated = await updatePatient(editing.id, input);
        showToast(`Patient ${updated.first_name} ${updated.last_name} updated`);
        editing = null;
      } else {
        const created = await createPatient(input, uuid());
        selectPatient(created);
        showToast(`Registered ${created.first_name} ${created.last_name} — patient selected`);
      }
      dialogOpen = false;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    } finally {
      saving = false;
    }
  }

  // Archive = soft-hide (standard EMR practice): the record and its
  // history stay intact; the patient leaves lists/pickers and cannot
  // be queued until restored. Records are never hard-deleted.
  async function submitArchive() {
    if (!archiveFor || archiving) return;
    const target = archiveFor;
    archiving = true;
    try {
      await archivePatient(target.id);
      showToast(`Patient ${target.first_name} ${target.last_name} archived — record kept, hidden from lists`);
      if (store.patient?.id === target.id) {
        selectPatient(null);
      }
      archiveFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Archive failed', 'err');
    } finally {
      archiving = false;
    }
  }

  async function submitRestore(p: Patient) {
    try {
      await restorePatient(p.id);
      showToast(`Patient ${p.first_name} ${p.last_name} restored`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }
</script>

<div>
  <Card class="gap-0 p-4">
    <div class="mb-3 flex items-center gap-2">
      <div class="relative flex w-full items-center sm:w-80">
        <Input bind:ref={searchRef} bind:value={query} class="pr-8" placeholder="Search name or patient number (e.g. PT-000124)…" aria-label="Search patients" />
        {#if query}
          <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear patient search" title="Clear patient search" onclick={() => { query = ''; searchRef?.focus(); }}>
            <X size={14} aria-hidden="true" />
          </button>
        {/if}
      </div>
      <label class="flex shrink-0 items-center gap-1.5 text-sm"><Checkbox bind:checked={showArchived} /> Show archived</label>
      <Button variant="secondary" onclick={startNew}><Plus size={14} aria-hidden="true" /> New patient</Button>
    </div>
    <div class="table-wrap table-wrap-sticky max-h-[60vh] overflow-auto">
      <Table>
        <TableHeader><TableRow><TableHead>Name</TableHead><TableHead>Sex</TableHead><TableHead>Age</TableHead><TableHead>Phone</TableHead><TableHead>Blood</TableHead><TableHead></TableHead></TableRow></TableHeader>
        <TableBody>
          {#each patients as p (p.id)}
            <TableRow class={cn(store.patient?.id === p.id && 'font-semibold', Boolean(p.archived_at) && 'opacity-60')}>
              <TableCell>
                <span class="flex flex-wrap items-center gap-1.5">
                  <NameId
                    name={`${p.first_name} ${p.middle_name ?? ''} ${p.last_name}`}
                    id={p.patient_number}
                    facts={[
                      sexLabel(p.sex),
                      patientAge(p.date_of_birth, p.dob_estimated) ? `Age ${patientAge(p.date_of_birth, p.dob_estimated)}` : null,
                      p.phone ? `Phone ${p.phone}` : null,
                      p.blood_group ? `Blood group ${p.blood_group}` : null,
                      p.allergies ? `Allergy: ${p.allergies}` : null,
                    ]}
                  />
                  {#if p.allergies}
                    <span class="inline-flex items-center gap-1 rounded-full border border-destructive px-1.5 py-0.5 text-[11px] font-semibold text-destructive" title={`Allergy: ${p.allergies}`}>
                      <TriangleAlert size={11} aria-hidden="true" /> Allergy<span class="sr-only">: {p.allergies}</span>
                    </span>
                  {/if}
                </span>
              </TableCell>
              <TableCell>{sexLabel(p.sex)}</TableCell>
              <TableCell>{patientAge(p.date_of_birth, p.dob_estimated) || '—'}</TableCell>
              <TableCell>{p.phone ?? '—'}</TableCell>
              <TableCell>{p.blood_group ?? '—'}</TableCell>
              <TableCell class="whitespace-nowrap">
                {#if p.archived_at}
                  <span class="text-muted-foreground mr-1 text-xs font-semibold">Archived</span>
                  <Button variant="secondary" size="sm" onclick={() => void submitRestore(p)}>Restore</Button>
                {:else}
                  {#if !canConsult && canQueue}
                    <Button variant="secondary" onclick={() => queuePatient(p)}>Add to queue</Button>
                  {:else}
                    <Button variant="secondary" onclick={() => selectForWork(p)}>{canConsult ? 'Open' : 'Select'}</Button>
                  {/if}
                  <Button variant="secondary" size="sm" onclick={() => startEdit(p)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button>
                  <Button size="sm" variant="ghost" onclick={() => { archiveFor = p; archiveOpen = true; }}>Archive</Button>
                {/if}
              </TableCell>
            </TableRow>
          {/each}
          {#if !patients.length}<TableRow><TableCell colspan={6} class="text-muted-foreground">No patients found.</TableCell></TableRow>{/if}
        </TableBody>
      </Table>
    </div>

    {#if store.patient}
      <div class="mt-4 border-t pt-3 border-border">
        <div class="flex flex-wrap items-center gap-2">
          <h4 class="font-semibold">
            <NameId
              name={`${store.patient.first_name} ${store.patient.last_name}`}
              id={store.patient.patient_number}
              facts={[
                store.patient.blood_group ? `Blood group ${store.patient.blood_group}` : null,
                store.patient.allergies ? `Allergy: ${store.patient.allergies}` : null,
                store.patient.chronic_conditions,
              ]}
            />
          </h4>
          {#if !canConsult && canQueue}
            <Button variant="secondary" class="ml-auto" onclick={() => queuePatient(store.patient!)}>Add to queue</Button>
          {/if}
        </div>
        {#if canConsult}
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground mt-2">Past encounters</p>
          {#if encounters.length}
            <ul class="space-y-1 text-sm">
              {#each encounters as e (e.id)}
                <li>
                  <Button variant="secondary" onclick={() => { store.encounterId = e.id; go('consultation'); }}>
                    {fmtDate(e.started_at)} · {e.status}
                  </Button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="text-muted-foreground text-sm">No encounters yet. Add the patient to the queue to start one.</p>
          {/if}
        {/if}
      </div>
    {/if}
  </Card>

  {#snippet patientFooter(requestClose: () => void)}
    <div class="flex justify-end gap-2">
      <Button variant="secondary" type="button" onclick={() => requestClose()}>Cancel</Button>
      <Button type="submit" form="patient-form" variant="default" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}{saving ? 'Saving…' : editing ? 'Save changes' : 'Register'}</Button>
    </div>
  {/snippet}

  <Dialog.Root bind:open={dialogOpen}>
    <Dialog.Portal>
      <Dialog.Overlay class="bg-black/50" />
      <Dialog.Content
        showCloseButton={false}
        onOpenAutoFocus={focusFirstField}
        onInteractOutside={(e) => {
          if (isDirty) {
            e.preventDefault();
            discardOpen = true;
          }
        }}
        onEscapeKeydown={(e) => {
          if (isDirty) {
            e.preventDefault();
            discardOpen = true;
          }
        }}
        class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
      >
        <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
          <div class="min-w-0 flex-1">
            <Dialog.Title class="text-lg font-semibold">{editing ? `Edit ${editing.first_name} ${editing.last_name}` : 'Register patient'}</Dialog.Title>
            <Dialog.Description class="sr-only">{editing ? `Edit ${editing.first_name} ${editing.last_name}` : 'Register patient'}</Dialog.Description>
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            class="shrink-0"
            aria-label="Close"
            onclick={() => {
              if (isDirty) discardOpen = true;
              else dialogOpen = false;
            }}><X size={16} /></Button
          >
        </div>
        <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <form id="patient-form" onsubmit={submit}>
    <div class="space-y-4">
      <section class="space-y-2">
        <h4 class="font-semibold">Essentials</h4>
        <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
          <Field label="First name" forId="pf-first-name" required><Input id="pf-first-name" required bind:value={form.first_name} /></Field>
          <Field label="Last name" forId="pf-last-name" required><Input id="pf-last-name" required bind:value={form.last_name} /></Field>
        </div>
        {#if !editing && possibleDuplicates.length}
          <div class="rounded-lg border border-warning bg-accent p-2 text-xs">
            <p class="mb-1 flex items-center gap-1 font-semibold"><TriangleAlert size={13} aria-hidden="true" /> Possible existing records — check before registering a duplicate:</p>
            <ul class="space-y-1">
              {#each possibleDuplicates as d (d.id)}
                <li class="flex flex-wrap items-center gap-2">
                  <span class="font-medium">{d.first_name} {d.last_name}</span>
                  <span class="text-muted-foreground font-mono">{d.patient_number}</span>
                  <Button size="sm" variant="ghost" class="ml-auto" onclick={() => { selectPatient(d); dialogOpen = false; showToast(`Selected existing patient ${d.first_name} ${d.last_name}`); }}>Use this patient</Button>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
        <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
          <Field label="Sex" required>
            <Select.Root
              type="single"
              required
              value={form.sex === '' ? '__empty__' : form.sex}
              onValueChange={(v) => {
                form.sex = v === '__empty__' ? '' : v;
              }}
            >
              <Select.Trigger aria-label="Sex" class="w-full">
                <Select.Value placeholder="Select sex" />
              </Select.Trigger>
              <Select.Portal>
                <Select.Content>
                  <Select.Group>
                    {#each [
                      { value: 'F', label: 'Female' },
                      { value: 'M', label: 'Male' },
                      { value: 'U', label: 'Unknown' },
                    ] as opt (opt.value)}
                      <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                    {/each}
                  </Select.Group>
                </Select.Content>
              </Select.Portal>
            </Select.Root>
          </Field>
          <Field label="Phone" forId="pf-phone"><Input id="pf-phone" bind:value={form.phone} /></Field>
        </div>
        <div>
          <Label>Date of birth</Label>
          <div class="mt-1">
            <ToggleGroup.Root
              type="single"
              size="sm"
              value={useAge ? 'age' : 'dob'}
              onValueChange={(v) => {
                if (v) setDobMode(v === 'age');
              }}
              aria-label="Date of birth or age"
              class="flex flex-wrap gap-2"
            >
              {#each [
                { value: 'dob', label: 'Date of birth' },
                { value: 'age', label: 'Age only' },
              ] as opt (opt.value)}
                <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
              {/each}
            </ToggleGroup.Root>
          </div>
        </div>
        {#if useAge}
          <div class="flex gap-2">
            <Input inputmode="numeric" placeholder="Years" aria-label="Age in years" bind:value={ageYears} />
            <Input inputmode="numeric" placeholder="Months" aria-label="Age in months" bind:value={ageMonths} />
          </div>
          <p class="text-muted-foreground text-xs">An approximate date of birth will be recorded from this age.</p>
        {:else}
          <Field label="Birth date" hint={ageFromDob ? `Age: ${ageFromDob}` : undefined}>
            <DatePicker bind:value={form.date_of_birth} label="Date of birth" maxValue={todayLocal} />
          </Field>
        {/if}
      </section>
      <details class="rounded-lg border border-border" bind:open={moreOpen}>
        <summary class="cursor-pointer px-3 py-2 text-sm font-semibold">More details <span class="text-muted-foreground font-normal">(optional — safety, contact, next of kin)</span></summary>
        <div class="space-y-4 border-t border-border p-3">
          <section class="space-y-2">
            <h4 class="font-semibold">Clinical safety</h4>
            <Field label="Allergies" forId="pf-allergies" hint="Pick from the list or add your own — shown in red on the patient banner everywhere">
              <CommandPicker
                mode="multi"
                bind:picked={allergyPicked}
                options={allergyOptions}
                inputId="pf-allergies"
                placeholder="Search allergens…"
                ariaLabel="Allergies"
                emptyText="No allergens match."
                onQueryChange={(q) => (allergyQuery = q)}
                onSelectOption={(o) => onListSelect(() => allergyPicked, (v) => (allergyPicked = v), o)}
              />
            </Field>
            <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
              <Field label="Blood group">
                <Select.Root
                  type="single"
                  value={form.blood_group === '' ? '__empty__' : form.blood_group}
                  onValueChange={(v) => {
                    form.blood_group = v === '__empty__' ? '' : v;
                  }}
                >
                  <Select.Trigger aria-label="Blood group" class="w-full">
                    <Select.Value placeholder="— select —" />
                  </Select.Trigger>
                  <Select.Portal>
                    <Select.Content>
                      <Select.Group>
                        {@const selectOptions = [{ value: '', label: '—' }, ...['O+', 'O-', 'A+', 'A-', 'B+', 'B-', 'AB+', 'AB-'].map((v) => ({ value: v, label: v }))]}}
                        {#each selectOptions as opt (opt.value)}
                          <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                        {/each}
                      </Select.Group>
                    </Select.Content>
                  </Select.Portal>
                </Select.Root>
              </Field>
              <Field label="Chronic conditions" forId="pf-chronic">
                <CommandPicker
                  mode="multi"
                  bind:picked={chronicPicked}
                  options={chronicOptions}
                  inputId="pf-chronic"
                  placeholder="Search conditions…"
                  ariaLabel="Chronic conditions"
                  emptyText="No conditions match."
                  onQueryChange={(q) => (chronicQuery = q)}
                  onSelectOption={(o) => onListSelect(() => chronicPicked, (v) => (chronicPicked = v), o)}
                />
              </Field>
            </div>
          </section>
          <section class="space-y-2">
            <h4 class="font-semibold">Contact & next of kin</h4>
            <Field label="Middle name" forId="pf-middle-name"><Input id="pf-middle-name" bind:value={form.middle_name} /></Field>
            <Field label="Address" forId="pf-address"><Input id="pf-address" bind:value={form.address} /></Field>
            <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
              <Field label="Next of kin" forId="pf-next-of-kin"><Input id="pf-next-of-kin" bind:value={form.next_of_kin} /></Field>
              <Field label="Kin phone" forId="pf-next-of-kin-phone"><Input id="pf-next-of-kin-phone" bind:value={form.next_of_kin_phone} /></Field>
            </div>
          </section>
        </div>
      </details>
    </div>
  </form>
        </div>
        <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render patientFooter(() => { if (isDirty) discardOpen = true; else dialogOpen = false; })}</div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>

  <AlertDialog.Root bind:open={discardOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Discard changes?</AlertDialog.Title>
          <AlertDialog.Description>You have unsaved changes. Discard them and close?</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              discardOpen = false;
              dialogOpen = false;
            }}>Discard changes</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>

  {#if archiveFor}
    <AlertDialog.Root bind:open={archiveOpen}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay class="bg-black/50" />
        <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
          <AlertDialog.Header class="text-left place-items-start">
            <AlertDialog.Title class="text-lg font-semibold">Archive this patient?</AlertDialog.Title>
            <AlertDialog.Description>{archiveFor.first_name} {archiveFor.last_name} ({archiveFor.patient_number}) will be hidden from patient lists and pickers and cannot be queued for visits. The record and its history are kept intact and the patient can be restored later — records are never deleted.</AlertDialog.Description>
          </AlertDialog.Header>
          <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
            <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
            <AlertDialog.Action
              variant="destructive"
              disabled={archiving}
              onclick={() => {
                void submitArchive();
                archiveOpen = false;
              }}>{archiving ? 'Archiving…' : 'Archive patient'}</AlertDialog.Action
            >
          </AlertDialog.Footer>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  {/if}
</div>
