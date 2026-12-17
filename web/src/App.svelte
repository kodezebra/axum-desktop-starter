<script lang="ts">
  import { onMount } from 'svelte';
  import { Activity, Plus, Search, Trash2 } from 'lucide-svelte';
  import {
    applyImport,
    createNote,
    createRole,
    createUser,
    deleteNote,
    getDiagnostics,
    getHealth,
    getLogs,
    getMe,
    listNotes,
    listRoles,
    listUsers,
    login,
    logout,
    previewImport,
    restartServer,
    restoreDatabase,
    setupAdmin,
    shutdownServer,
    setupStatus,
    setRolePermissions,
    updateNote,
    updateUser,
    type AppUser,
    type Diagnostics,
    type ImportPreview,
    type Note,
    type Role,
    type SessionUser,
  } from './lib/api';
  import { onChange } from './lib/realtime';

  let appName = $state('App');
  let healthMode = $state('');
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
  let online = $state(true);
  let draftReady = false;

  interface OutboxItem {
    id: string;
    title: string;
    body: string;
    queuedAt: number;
  }
  let outbox = $state<OutboxItem[]>(loadOutbox());

  function loadOutbox(): OutboxItem[] {
    try {
      const parsed = JSON.parse(localStorage.getItem('outbox') ?? '[]');
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }
  let showDiag = $state(false);
  let diag = $state<Diagnostics | null>(null);
  let logs = $state('');
  let diagStatus = $state('');
  let importPayload = $state<unknown>(null);
  let importPreview = $state<ImportPreview | null>(null);

  // Auth
  let me = $state<SessionUser | null>(null);
  let authReady = $state(false);
  let needsSetup = $state(false);
  let loginUsername = $state('');
  let loginPassword = $state('');
  let setupDisplay = $state('');
  let stopSession: (() => void) | null = null;
  let usersList = $state<AppUser[]>([]);
  let rolesList = $state<Role[]>([]);
  let catalog = $state<string[]>([]);
  let roleDrafts = $state<Record<string, string[]>>({});
  let newUser = $state({ username: '', display_name: '', password: '', role_id: '' });
  let newRoleName = $state('');
  let remoteNotice = $state(false);
  const dirty = $derived(
    selectedId !== null && (draftTitle !== savedTitle || draftBody !== savedBody),
  );

  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  function isOfflineError(e: unknown): boolean {
    return e instanceof TypeError;
  }

  function persistOutbox() {
    try {
      localStorage.setItem('outbox', JSON.stringify(outbox));
    } catch {}
  }

  function pendingNotes(): Note[] {
    return outbox.map((item) => ({
      id: item.id,
      title: item.title,
      body: item.body,
      created_at: item.queuedAt,
      updated_at: item.queuedAt,
      pending: true,
    }));
  }

  function mergePending(serverNotes: Note[]): Note[] {
    const ids = new Set(outbox.map((o) => o.id));
    return [...pendingNotes(), ...serverNotes.filter((n) => !ids.has(n.id))];
  }

  function saveCache(serverNotes: Note[]) {
    try {
      localStorage.setItem('notesCache', JSON.stringify(serverNotes));
    } catch {}
  }

  function loadCache(): Note[] {
    try {
      const parsed = JSON.parse(localStorage.getItem('notesCache') ?? '[]');
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }

  function uuidV4(): string {
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
  }

  function readDraft(key: string): { title: string; body: string } | null {
    try {
      const parsed = JSON.parse(localStorage.getItem(`draft:${key}`) ?? 'null');
      return parsed && typeof parsed.title === 'string' ? parsed : null;
    } catch {
      return null;
    }
  }

  function clearDraft(key: string) {
    try {
      localStorage.removeItem(`draft:${key}`);
    } catch {}
  }

  // Draft autosave (after initial load, so stored drafts are restored first).
  $effect(() => {
    if (!draftReady) return;
    const key = selectedId ?? 'new';
    try {
      if (draftTitle || draftBody) {
        localStorage.setItem(`draft:${key}`, JSON.stringify({ title: draftTitle, body: draftBody }));
      } else {
        localStorage.removeItem(`draft:${key}`);
      }
    } catch {}
  });

  async function flushOutbox() {
    if (outbox.length === 0) return;
    for (const item of [...outbox]) {
      try {
        await createNote(item.title, item.body, item.id);
      } catch {
        return; // still offline; retry on next reconnect/focus
      }
      outbox = outbox.filter((o) => o.id !== item.id);
      persistOutbox();
    }
    await load();
  }

  async function load() {
    loading = true;
    error = '';
    try {
      const serverNotes = await listNotes(search);
      online = true;
      if (!search.trim()) saveCache(serverNotes);
      notes = mergePending(serverNotes);
    } catch (e) {
      if (isOfflineError(e)) {
        online = false;
        notes = mergePending(loadCache());
      } else {
        error = e instanceof Error ? e.message : 'Could not load notes';
      }
    } finally {
      loading = false;
    }
  }

  function select(note: Note) {
    const draft = note.pending ? null : readDraft(note.id);
    selectedId = note.id;
    draftTitle = draft?.title ?? note.title;
    draftBody = draft?.body ?? note.body;
    savedTitle = note.title;
    savedBody = note.body;
    savedUpdatedAt = note.updated_at;
    remoteNotice = false;
  }

  function newNote() {
    const draft = readDraft('new');
    selectedId = null;
    draftTitle = draft?.title ?? '';
    draftBody = draft?.body ?? '';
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
      if (me?.permissions.includes('users.manage') || me?.permissions.includes('roles.manage')) {
        const data = await listRoles();
        catalog = data.catalog;
        rolesList = data.roles;
        roleDrafts = Object.fromEntries(data.roles.map((r) => [r.id, [...r.permissions]]));
        if (me.permissions.includes('users.manage')) {
          usersList = await listUsers();
          if (!newUser.role_id && rolesList.length > 0) newUser.role_id = rolesList[0].id;
        }
      }
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not load diagnostics';
    }
  }

  async function submitCreateUser(event: SubmitEvent) {
    event.preventDefault();
    try {
      await createUser({ ...newUser });
      newUser = { username: '', display_name: '', password: '', role_id: newUser.role_id };
      await loadDiag();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not create user';
    }
  }

  async function changeUserRole(user: AppUser, event: Event) {
    const roleId = (event.currentTarget as HTMLSelectElement).value;
    try {
      await updateUser(user.id, { roleId });
      await loadDiag();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not update user';
    }
  }

  async function toggleUserActive(user: AppUser) {
    try {
      await updateUser(user.id, { active: !user.active });
      await loadDiag();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not update user';
    }
  }

  async function resetUserPassword(user: AppUser) {
    const password = prompt(`New password for ${user.username} (min 8 characters):`);
    if (!password) return;
    try {
      await updateUser(user.id, { password });
      diagStatus = `Password reset for ${user.username}.`;
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not reset password';
    }
  }

  async function submitCreateRole(event: SubmitEvent) {
    event.preventDefault();
    try {
      await createRole(newRoleName.trim());
      newRoleName = '';
      await loadDiag();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not create role';
    }
  }

  async function saveRolePermissions(role: Role) {
    try {
      await setRolePermissions(role.id, roleDrafts[role.id] ?? []);
      diagStatus = `Permissions saved for role "${role.name}".`;
      await loadDiag();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not save role permissions';
    }
  }

  async function onImportFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    importPreview = null;
    importPayload = null;
    if (!file) return;
    try {
      const payload: unknown = JSON.parse(await file.text());
      importPayload = payload;
      importPreview = await previewImport(payload);
      diagStatus = '';
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Could not read import file';
    }
    input.value = '';
  }

  async function onApplyImport() {
    if (!importPayload) return;
    try {
      const report = await applyImport(importPayload);
      diagStatus = `Imported: ${report.creates} created, ${report.updates} updated, ${report.deletes} deleted, ${report.skips} skipped.`;
      importPayload = null;
      importPreview = null;
      await loadDiag();
      await load();
    } catch (e) {
      diagStatus = e instanceof Error ? e.message : 'Import failed';
    }
  }

  const isLoopbackHost = ['127.0.0.1', 'localhost', '::1'].includes(location.hostname);

  async function onRestartServer() {
    if (!confirm('Restart the server now? Connected clients will reconnect in a few seconds.')) return;
    try {
      await restartServer();
      diagStatus = 'Server is restarting — reopen this page in a few seconds.';
    } catch (e) {
      diagStatus = e instanceof TypeError
        ? 'Server is restarting — reopen this page in a few seconds.'
        : e instanceof Error ? e.message : 'Restart failed';
    }
  }

  async function onShutdownServer() {
    if (!confirm('Shut down the server now? It will stay down until someone starts it again.')) return;
    try {
      await shutdownServer();
      diagStatus = 'Server is shutting down.';
    } catch (e) {
      diagStatus = e instanceof TypeError
        ? 'Server is shutting down.'
        : e instanceof Error ? e.message : 'Shutdown failed';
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
    void flushOutbox();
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
      clearDraft('new');
      clearDraft(saved.id);
      await load();
    } catch (e) {
      if (isOfflineError(e)) {
        online = false;
        if (!selectedId) {
          // Offline create: queue locally with a client-generated id.
          const item: OutboxItem = {
            id: uuidV4(),
            title: draftTitle.trim(),
            body: draftBody,
            queuedAt: Date.now(),
          };
          outbox = [...outbox, item];
          persistOutbox();
          clearDraft('new');
          notes = [
            {
              id: item.id,
              title: item.title,
              body: item.body,
              created_at: item.queuedAt,
              updated_at: item.queuedAt,
              pending: true,
            },
            ...notes,
          ];
          newNote();
          error = '';
        } else {
          error = 'You are offline. Your draft is saved on this device.';
        }
      } else {
        error = e instanceof Error ? e.message : 'Could not save note';
      }
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!selectedId) return;
    error = '';
    try {
      await deleteNote(selectedId);
      clearDraft(selectedId);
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

  function startSession() {
    void (async () => {
      try {
        const info = await getHealth();
        appName = info.appName;
        healthMode = info.mode ?? '';
        document.title = info.appName;
      } catch {
        // keep generic title
      }
      await load();
      draftReady = true;
    })();

    const unsubscribe = onChange(
      (event) => {
        if (event.entity === 'note' || event.action === 'resync') {
          if (event.entity === 'note' && event.id === selectedId && dirty && event.action !== 'created') {
            remoteNotice = true;
          }
          void load();
        }
      },
      (connected) => {
        online = connected;
        if (connected) void flushOutbox();
      },
    );
    window.addEventListener('focus', refreshAll);
    stopSession = () => {
      unsubscribe();
      window.removeEventListener('focus', refreshAll);
    };
  }

  async function submitLogin(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    try {
      me = needsSetup
        ? await setupAdmin(loginUsername, setupDisplay.trim() || loginUsername, loginPassword)
        : await login(loginUsername, loginPassword);
      needsSetup = false;
      loginPassword = '';
      startSession();
    } catch (e) {
      error = e instanceof Error ? e.message : 'Login failed';
    }
  }

  async function doLogout() {
    await logout();
    stopSession?.();
    stopSession = null;
    me = null;
  }

  onMount(() => {
    const onExpired = () => {
      stopSession?.();
      stopSession = null;
      me = null;
    };
    window.addEventListener('auth-expired', onExpired);
    void (async () => {
      try {
        needsSetup = (await setupStatus()).needsSetup;
      } catch {}
      try {
        me = await getMe();
      } catch {
        me = null;
      }
      authReady = true;
      if (me) startSession();
    })();
    return () => {
      window.removeEventListener('auth-expired', onExpired);
      stopSession?.();
    };
  });
</script>

{#if me}
<div class="flex h-full flex-col bg-stone-100 text-stone-900">
  <header class="flex items-center justify-between border-b border-stone-200 bg-white px-4 py-3">
    <h1 class="text-lg font-semibold">{appName}</h1>
    <div class="flex items-center gap-2">
      <span class="text-sm text-stone-600">{me.displayName} ({me.roleName})</span>
      <button
        class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100"
        onclick={doLogout}
      >
        Logout
      </button>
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

  {#if healthMode === 'local'}
    <p class="mx-4 mt-3 rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-800" role="status">
      Working locally on this device — changes are not on the host yet.
    </p>
  {/if}

  {#if !online || outbox.length > 0}
    <p class="mx-4 mt-3 rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-800" role="status">
      {#if !online}
        Connection to the server lost — showing last known data.
      {:else}
        Back online.
      {/if}
      {#if outbox.length > 0}
        {outbox.length} note{outbox.length === 1 ? '' : 's'} waiting to sync.
      {/if}
    </p>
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
          <div class="flex items-center gap-2">
            {#if isLoopbackHost}
              <button class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100" onclick={onRestartServer}>
                Restart server
              </button>
              <button class="rounded-md border border-red-300 px-3 py-1.5 text-sm text-red-700 hover:bg-red-50" onclick={onShutdownServer}>
                Shut down
              </button>
            {/if}
            <button class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100" onclick={loadDiag}>
              Refresh
            </button>
          </div>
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
            <dt class="text-stone-500">Integrity</dt><dd>{diag.integrity}</dd>
            <dt class="text-stone-500">Uptime</dt><dd>{diag.uptimeSecs}s</dd>
          </dl>
        {/if}
        <div class="flex flex-wrap items-center gap-2">
          <a href="/api/backup" class="rounded-md bg-teal-700 px-3 py-1.5 text-sm font-medium text-white hover:bg-teal-800">Download backup</a>
          <a href="/api/export" class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100">Export JSON</a>
          <span class="text-xs text-stone-500">Downloads go to your Downloads folder.</span>
          <label class="cursor-pointer rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100">
            Restore backup…
            <input type="file" accept=".db" class="hidden" onchange={onRestoreFile} />
          </label>
        </div>
        <section class="rounded-md bg-white p-4">
          <h3 class="text-sm font-semibold">Import from an offline device</h3>
          <p class="mt-1 text-xs text-stone-500">
            Choose a JSON export taken from a device that worked offline. Nothing is applied until you confirm the preview; a backup is taken first.
          </p>
          <div class="mt-2 flex flex-wrap items-center gap-2">
            <label class="cursor-pointer rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100">
              Choose export…
              <input type="file" accept=".json,application/json" class="hidden" onchange={onImportFile} />
            </label>
            {#if importPreview}
              <button
                class="rounded-md bg-teal-700 px-3 py-1.5 text-sm font-medium text-white hover:bg-teal-800"
                onclick={onApplyImport}
              >
                Apply import
              </button>
            {/if}
          </div>
          {#if importPreview}
            <p class="mt-2 text-sm">
              Preview: {importPreview.creates} to create, {importPreview.updates} to update,
              {importPreview.deletes} to delete, {importPreview.skips} skipped.
              {#if importPreview.conflicts.length > 0}
                <span class="font-medium text-amber-700">
                  {importPreview.conflicts.length} conflict(s) will be skipped (host copy is newer).
                </span>
              {/if}
            </p>
          {/if}
        </section>
        {#if me.permissions.includes('users.manage')}
          <section class="rounded-md bg-white p-4">
            <h3 class="text-sm font-semibold">Users</h3>
            <ul class="mt-2 divide-y divide-stone-100">
              {#each usersList as user (user.id)}
                <li class="flex flex-wrap items-center gap-2 py-2 text-sm">
                  <span class="font-medium">{user.display_name}</span>
                  <span class="text-stone-500">@{user.username}</span>
                  <select
                    class="rounded-md border border-stone-300 px-2 py-1 text-xs"
                    value={user.role_id}
                    onchange={(e) => changeUserRole(user, e)}
                  >
                    {#each rolesList as role (role.id)}
                      <option value={role.id}>{role.name}</option>
                    {/each}
                  </select>
                  <span class="text-xs {user.active ? 'text-teal-700' : 'text-red-600'}">{user.active ? 'active' : 'disabled'}</span>
                  <button class="text-xs text-teal-700 hover:underline" onclick={() => toggleUserActive(user)}>
                    {user.active ? 'Disable' : 'Enable'}
                  </button>
                  <button class="text-xs text-teal-700 hover:underline" onclick={() => resetUserPassword(user)}>
                    Reset password
                  </button>
                </li>
              {/each}
            </ul>
            <form class="mt-3 flex flex-wrap gap-2" onsubmit={submitCreateUser}>
              <input required placeholder="username" bind:value={newUser.username} class="rounded-md border border-stone-300 px-2 py-1.5 text-sm" />
              <input required placeholder="Display name" bind:value={newUser.display_name} class="rounded-md border border-stone-300 px-2 py-1.5 text-sm" />
              <input required type="password" placeholder="Password (min 8)" bind:value={newUser.password} class="rounded-md border border-stone-300 px-2 py-1.5 text-sm" />
              <select bind:value={newUser.role_id} class="rounded-md border border-stone-300 px-2 py-1.5 text-sm">
                {#each rolesList as role (role.id)}
                  <option value={role.id}>{role.name}</option>
                {/each}
              </select>
              <button type="submit" class="rounded-md bg-teal-700 px-3 py-1.5 text-sm font-medium text-white hover:bg-teal-800">Create user</button>
            </form>
          </section>
        {/if}

        {#if me.permissions.includes('roles.manage')}
          <section class="rounded-md bg-white p-4">
            <h3 class="text-sm font-semibold">Roles &amp; permissions</h3>
            <form class="mt-2 flex gap-2" onsubmit={submitCreateRole}>
              <input required placeholder="New role name (e.g. billing)" bind:value={newRoleName} class="rounded-md border border-stone-300 px-2 py-1.5 text-sm" />
              <button type="submit" class="rounded-md border border-stone-300 px-3 py-1.5 text-sm hover:bg-stone-100">Create role</button>
            </form>
            {#each rolesList as role (role.id)}
              <div class="mt-3 border-t border-stone-100 pt-3">
                <p class="text-sm font-medium">{role.name} {#if role.builtin}<span class="text-xs font-normal text-stone-400">(built-in)</span>{/if}</p>
                <div class="mt-1 flex flex-wrap gap-x-3 gap-y-1">
                  {#each catalog as perm (perm)}
                    <label class="flex items-center gap-1 text-xs">
                      <input type="checkbox" value={perm} bind:group={roleDrafts[role.id]} />
                      {perm}
                    </label>
                  {/each}
                </div>
                <button class="mt-2 rounded-md border border-stone-300 px-3 py-1 text-xs hover:bg-stone-100" onclick={() => saveRolePermissions(role)}>
                  Save permissions
                </button>
              </div>
            {/each}
          </section>
        {/if}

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
              {#if note.pending}
                <span class="block text-xs font-medium text-amber-700">Pending sync</span>
              {/if}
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

{:else if !authReady}
  <p class="p-8 text-sm text-stone-500">Loading…</p>
{:else}
  <main class="flex h-full items-center justify-center bg-stone-100 p-4">
    <form class="w-full max-w-sm rounded-lg bg-white p-6 shadow" onsubmit={submitLogin}>
      <h1 class="text-lg font-semibold">{needsSetup ? 'Create the first admin account' : 'Log in'}</h1>
      {#if needsSetup}
        <p class="mt-1 text-sm text-stone-500">No users exist yet. This first account becomes the administrator. Only do this on the host machine itself.</p>
      {/if}
      {#if error}
        <p class="mt-3 rounded-md bg-red-50 px-3 py-2 text-sm text-red-700" role="alert">{error}</p>
      {/if}
      {#if needsSetup}
        <label class="mt-4 block text-sm">
          Display name
          <input type="text" bind:value={setupDisplay} class="mt-1 block w-full rounded-md border border-stone-300 px-3 py-2 text-sm outline-none focus:border-teal-600" />
        </label>
      {/if}
      <label class="mt-3 block text-sm">
        Username
        <input type="text" required autocomplete="username" bind:value={loginUsername} class="mt-1 block w-full rounded-md border border-stone-300 px-3 py-2 text-sm outline-none focus:border-teal-600" />
      </label>
      <label class="mt-3 block text-sm">
        Password
        <input type="password" required autocomplete="current-password" bind:value={loginPassword} class="mt-1 block w-full rounded-md border border-stone-300 px-3 py-2 text-sm outline-none focus:border-teal-600" />
      </label>
      <button type="submit" class="mt-4 w-full rounded-md bg-teal-700 px-4 py-2 text-sm font-medium text-white hover:bg-teal-800">
        {needsSetup ? 'Create admin and log in' : 'Log in'}
      </button>
    </form>
  </main>
{/if}
