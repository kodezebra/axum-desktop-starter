<script lang="ts">
  import { onMount } from 'svelte';
  import { Activity, Plus, Search, Trash2 } from 'lucide-svelte';
  import {
    createNote,
    deleteNote,
    getDiagnostics,
    getHealth,
    getLogs,
    listNotes,
    restoreDatabase,
    updateNote,
    type Diagnostics,
    type Note,
  } from './lib/api';
  import { onChange } from './lib/realtime';

  let appName = $state('App');
  let notes = $state<Note[]>([]);
  let selectedId = $state<string | null>(null);
  let draftTitle = $state('');
  let draftBody = $state('');
  let search = $state('');
  let loading = $state(true);
  let saving = $state(false);
  let error = $state('');
  let savedTitle = $state('');
  let savedBody = $state('');
  let savedUpdatedAt = $state(0);
  let showDiag = $state(false);
  let diag = $state<Diagnostics | null>(null);
  let logs = $state('');
  let diagStatus = $state('');
  let remoteNotice = $state(false);
  const dirty = $derived(
    selectedId !== null && (draftTitle !== savedTitle || draftBody !== savedBody),
  );

  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  async function load() {
    loading = true;
    error = '';
    try {
      notes = await listNotes(search);
    } catch (e) {
      error = e instanceof Error ? e.message : 'Could not load notes';
    } finally {
      loading = false;
    }
  }

  function select(note: Note) {
    selectedId = note.id;
    draftTitle = note.title;
    draftBody = note.body;
    savedTitle = note.title;
    savedBody = note.body;
    savedUpdatedAt = note.updated_at;
    remoteNotice = false;
  }

  function newNote() {
    selectedId = null;
    draftTitle = '';
    draftBody = '';
    savedTitle = '';
    savedBody = '';
    savedUpdatedAt = 0;
    remoteNotice = false;
  }

  async function loadDiag() {
    diagStatus = '';
    try {
      diag = await getDiagnostics();
      logs = await getLogs();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not load diagnostics';
    }
  }

  async function onRestoreFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    if (!confirm(`Restore database from "${file.name}"? The current database is backed up first, and the server will restart.`)) {
      input.value = '';
      return;
    }
    try {
      await restoreDatabase(file);
      diagStatus = 'Restore staged — the server is restarting. Reopen this page in a few seconds.';
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Restore failed';
    }
    input.value = '';
  }

  function refreshAll() {
    void load();
  }

  async function save() {
    if (saving) return;
    saving = true;
    error = '';
    try {
      const saved = selectedId
        ? await updateNote(selectedId, draftTitle, draftBody, savedUpdatedAt)
        : await createNote(draftTitle, draftBody);
      selectedId = saved.id;
      draftTitle = saved.title;
      draftBody = saved.body;
      savedTitle = saved.title;
      savedBody = saved.body;
      savedUpdatedAt = saved.updated_at;
      remoteNotice = false;
      await load();
    } catch (e) {
      error = e instanceof Error ? e.message : 'Could not save note';
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!selectedId) return;
    error = '';
    try {
      await deleteNote(selectedId);
      newNote();
      await load();
    } catch (e) {
      error = e instanceof Error ? e.message : 'Could not delete note';
    }
  }

  function onSearchInput() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(load, 200);
  }

  onMount(() => {
    void (async () => {
      try {
        const info = await getHealth();
        appName = info.appName;
        document.title = info.appName;
      } catch {
        // keep generic title
      }
      await load();
    })();

    const unsubscribe = onChange((event) => {
      if (event.entity === 'note' || event.action === 'resync') {
        if (event.entity === 'note' && event.id === selectedId && dirty && event.action !== 'created') {
          remoteNotice = true;
        }
        void load();
      }
    });
    window.addEventListener('focus', refreshAll);
    return () => {
      unsubscribe();
      window.removeEventListener('focus', refreshAll);
    };
  });
</script>

<div class="flex h-full flex-col bg-stone-100 text-stone-900">
  <header class="flex items-center justify-between border-b border-stone-200 bg-white px-4 py-3">
    <h1 class="text-lg font-semibold">{appName}</h1>
    <div class="flex items-center gap-2">
      <button
        class="inline-flex items-center gap-1.5 rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100"
        onclick={() => {
          showDiag = !showDiag;
          if (showDiag) void loadDiag();
        }}
      >
        <Activity size={16} /> {showDiag ? 'Notes' : 'Diagnostics'}
      </button>
      <button
        class="inline-flex items-center gap-1.5 rounded-md bg-teal-700 px-3 py-1.5 text-sm font-medium text-white hover:bg-teal-800"
        onclick={newNote}
      >
        <Plus size={16} /> New note
      </button>
    </div>
  </header>

  {#if error}
    <p class="mx-4 mt-3 rounded-md bg-red-50 px-3 py-2 text-sm text-red-700" role="alert">{error}</p>
  {/if}

  {#if remoteNotice}
    <p class="mx-4 mt-3 rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-800" role="status">
      This note was changed elsewhere. Your draft is unchanged — Save to overwrite, or re-open the note to load the latest version.
    </p>
  {/if}

  {#if showDiag}
    <main class="min-h-0 flex-1 overflow-y-auto p-4">
      <div class="mx-auto max-w-2xl space-y-4">
        <div class="flex items-center justify-between">
          <h2 class="text-base font-semibold">Diagnostics</h2>
          <button class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100" onclick={loadDiag}>
            Refresh
          </button>
        </div>
        {#if diagStatus}<p class="rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-800">{diagStatus}</p>{/if}
        {#if diag}
          <dl class="grid grid-cols-[140px_1fr] gap-x-3 gap-y-1 rounded-md bg-white p-4 text-sm">
            <dt class="text-stone-500">Version</dt><dd>{diag.version}</dd>
            <dt class="text-stone-500">Port</dt><dd>{diag.port}</dd>
            <dt class="text-stone-500">LAN mode</dt><dd>{diag.lan ? `On (${diag.lanHostname})` : 'Off'}</dd>
            <dt class="text-stone-500">Data directory</dt><dd class="break-all">{diag.dataDir}</dd>
            <dt class="text-stone-500">Database</dt><dd class="break-all">{diag.dbPath} ({Math.max(1, Math.round(diag.dbSizeBytes / 1024))} KB)</dd>
            <dt class="text-stone-500">Notes</dt><dd>{diag.noteCount}</dd>
            <dt class="text-stone-500">Uptime</dt><dd>{diag.uptimeSecs}s</dd>
          </dl>
        {/if}
        <div class="flex flex-wrap items-center gap-2">
          <a href="/api/backup" class="rounded-md bg-teal-700 px-3 py-1.5 text-sm font-medium text-white hover:bg-teal-800">Download backup</a>
          <a href="/api/export" class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100">Export JSON</a>
          <label class="cursor-pointer rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100">
            Restore backup…
            <input type="file" accept=".db" class="hidden" onchange={onRestoreFile} />
          </label>
        </div>
        <section>
          <h3 class="mb-2 text-sm font-semibold">Recent log</h3>
          <pre class="max-h-64 overflow-auto rounded-md bg-stone-900 p-3 text-xs leading-relaxed text-stone-100">{logs || 'No log lines yet.'}</pre>
        </section>
      </div>
    </main>
  {:else}
  <div class="grid flex-1 grid-cols-1 overflow-hidden md:grid-cols-[300px_1fr]">
    <aside class="flex min-h-0 flex-col border-b border-stone-200 bg-white md:border-r md:border-b-0">
      <div class="relative p-3">
        <Search size={16} class="pointer-events-none absolute left-6 top-1/2 -translate-y-1/2 text-stone-400" />
        <input
          type="search"
          placeholder="Search notes…"
          bind:value={search}
          oninput={onSearchInput}
          class="w-full rounded-md border border-stone-300 py-2 pl-9 pr-3 text-sm outline-none focus:border-teal-600"
        />
      </div>
      <nav class="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {#if loading}
          <p class="px-2 py-4 text-sm text-stone-500">Loading…</p>
        {:else if notes.length === 0}
          <p class="px-2 py-4 text-sm text-stone-500">No notes yet. Create your first one.</p>
        {:else}
          {#each notes as note (note.id)}
            <button
              class="block w-full rounded-md px-3 py-2 text-left hover:bg-stone-100 {selectedId === note.id ? 'bg-teal-50' : ''}"
              onclick={() => select(note)}
            >
              <span class="block truncate text-sm font-medium">{note.title}</span>
              <span class="block truncate text-xs text-stone-500">{note.body}</span>
            </button>
          {/each}
        {/if}
      </nav>
    </aside>

    <main class="flex min-h-0 flex-col gap-3 p-4">
      <input
        type="text"
        placeholder="Title"
        bind:value={draftTitle}
        class="w-full rounded-md border border-stone-300 bg-white px-3 py-2 text-base font-medium outline-none focus:border-teal-600"
      />
      <textarea
        placeholder="Write…"
        bind:value={draftBody}
        class="min-h-0 flex-1 resize-none rounded-md border border-stone-300 bg-white px-3 py-2 text-sm outline-none focus:border-teal-600"
      ></textarea>
      <div class="flex items-center gap-2">
        <button
          class="rounded-md bg-teal-700 px-4 py-2 text-sm font-medium text-white hover:bg-teal-800 disabled:opacity-50"
          onclick={save}
          disabled={saving || draftTitle.trim() === ''}
        >
          {saving ? 'Saving…' : 'Save'}
        </button>
        {#if selectedId}
          <button
            class="inline-flex items-center gap-1.5 rounded-md border border-stone-300 bg-white px-3 py-2 text-sm text-red-700 hover:bg-red-50"
            onclick={remove}
          >
            <Trash2 size={16} /> Delete
          </button>
        {/if}
      </div>
    </main>
  </div>
  {/if}
</div>
