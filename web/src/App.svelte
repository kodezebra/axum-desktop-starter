<script lang="ts">
  import {
    authStatus,
    bootstrapAdmin,
    changeCredential,
    getHealth,
    login,
    logout as apiLogout,
    me,
    publicUsers,
    type PublicUser,
  } from './lib/api';
  import { onChange } from './lib/realtime';
  import { applyTheme, go, roleCan, roleLabel, showToast, store, type Screen } from './lib/store.svelte';
  import Dashboard from './screens/Dashboard.svelte';
  import Patients from './screens/Patients.svelte';
  import Queue from './screens/Queue.svelte';
  import Consultation from './screens/Consultation.svelte';
  import Pharmacy from './screens/Pharmacy.svelte';
  import Laboratory from './screens/Laboratory.svelte';
  import Billing from './screens/Billing.svelte';
  import Accounts from './screens/Accounts.svelte';
  import Staff from './screens/Staff.svelte';
  import Payroll from './screens/Payroll.svelte';
  import Users from './screens/Users.svelte';
  import Network from './screens/Network.svelte';
  import Settings from './screens/Settings.svelte';
  import {
    Activity, Building2, FlaskConical, IdCard, KeyRound, LayoutGrid, ListOrdered,
    Network as NetworkIcon, Pill, Plus, Receipt, Settings as SettingsIcon,
    Stethoscope, Users as UsersIcon, Wallet, WifiOff,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';

  let booted = $state(false);
  let needsSetup = $state(false);
  let picker = $state<PublicUser[]>([]);
  let selectedUser = $state<PublicUser | null>(null);
  let credential = $state('');
  let loginError = $state('');
  let busy = $state(false);
  let appName = $state('Droryx');
  let newCred = $state('');
  let curCred = $state('');
  let bootstrapName = $state('');
  let bootstrapCred = $state('');

  const NAV: { screen: Screen; label: string; icon: typeof Activity; area?: string }[] = [
    { screen: 'dashboard', label: 'Overview', icon: LayoutGrid },
    { screen: 'patients', label: 'Patients', icon: UsersIcon, area: 'patients' },
    { screen: 'queue', label: 'Queue', icon: ListOrdered, area: 'queue' },
    { screen: 'consultation', label: 'Consultation', icon: Stethoscope, area: 'consultation' },
    { screen: 'pharmacy', label: 'Pharmacy', icon: Pill, area: 'pharmacy' },
    { screen: 'laboratory', label: 'Laboratory', icon: FlaskConical, area: 'laboratory' },
    { screen: 'billing', label: 'Billing & Finance', icon: Receipt, area: 'billing' },
    { screen: 'accounts', label: 'Accounts', icon: Building2, area: 'accounts' },
    { screen: 'staff', label: 'Staff', icon: IdCard, area: 'staff' },
    { screen: 'payroll', label: 'Payroll', icon: Wallet, area: 'payroll' },
    { screen: 'users', label: 'Users', icon: KeyRound, area: 'users' },
    { screen: 'network', label: 'Network', icon: NetworkIcon },
    { screen: 'settings', label: 'Settings', icon: SettingsIcon },
  ];
  const TITLES: Record<Screen, string> = {
    dashboard: 'Overview', patients: 'Patients', queue: 'Appointments & Queue',
    consultation: 'Consultation', pharmacy: 'Pharmacy', laboratory: 'Laboratory',
    billing: 'Billing & Finance', accounts: 'Company Accounts', staff: 'Staff',
    payroll: 'Payroll', users: 'Users', network: 'Network', settings: 'Settings',
  };
  const visibleNav = $derived(
    NAV.filter((n) => !n.area || roleCan(store.user?.role, n.area)),
  );

  async function boot() {
    applyTheme();
    try {
      const health = await getHealth();
      appName = health.appName;
    } catch {
      // health shape is best-effort branding
    }
    try {
      const u = await me();
      store.user = u;
    } catch {
      store.user = null;
    }
    try {
      const status = await authStatus();
      needsSetup = status.needs_setup;
    } catch {
      needsSetup = false;
    }
    if (!needsSetup && !store.user) {
      try {
        picker = await publicUsers();
        selectedUser = picker[0] ?? null;
      } catch {
        picker = [];
      }
    }
    booted = true;
  }

  onMount(() => {
    void boot();
    const onExpired = () => {
      if (store.user) {
        store.user = null;
        showToast('Session expired — please sign in again', 'err');
        void boot();
      }
    };
    window.addEventListener('auth-expired', onExpired);
    return () => window.removeEventListener('auth-expired', onExpired);
  });

  $effect(() => {
    if (!store.user) return;
    const stop = onChange(
      () => {
        store.refreshTick += 1;
      },
      (online) => {
        store.online = online;
      },
    );
    return stop;
  });

  async function submitLogin(ev: SubmitEvent) {
    ev.preventDefault();
    if (!selectedUser) return;
    busy = true;
    loginError = '';
    try {
      const result = await login(selectedUser.username, credential);
      store.user = result;
      credential = '';
    } catch (e) {
      loginError = e instanceof Error ? e.message : 'Sign-in failed';
    } finally {
      busy = false;
    }
  }

  async function submitBootstrap(ev: SubmitEvent) {
    ev.preventDefault();
    busy = true;
    loginError = '';
    try {
      await bootstrapAdmin({ username: bootstrapName, credential: bootstrapCred });
      const result = await login(bootstrapName, bootstrapCred);
      store.user = result;
      needsSetup = false;
    } catch (e) {
      loginError = e instanceof Error ? e.message : 'Setup failed';
    } finally {
      busy = false;
    }
  }

  async function submitChange(ev: SubmitEvent) {
    ev.preventDefault();
    busy = true;
    loginError = '';
    try {
      const current = curCred;
      const updated = await changeCredential(current, newCred);
      store.user = updated;
      newCred = '';
      curCred = '';
      showToast('Credential updated');
    } catch (e) {
      loginError = e instanceof Error ? e.message : 'Could not change credential';
    } finally {
      busy = false;
    }
  }

  async function doLogout() {
    await apiLogout();
    store.user = null;
    store.patient = null;
    store.encounterId = '';
    await boot();
  }

  const initials = (name: string) =>
    name.split(/[\s_.-]+/).filter(Boolean).slice(0, 2).map((p) => p[0]?.toUpperCase()).join('') || '?';
</script>

{#if !booted}
  <div class="flex h-full items-center justify-center"><p class="muted">Starting {appName}…</p></div>
{:else if !store.user}
  <div class="flex h-full items-center justify-center p-4">
    <div class="card w-full max-w-md">
      <h1 class="mb-1 text-xl font-semibold">{appName} Clinic</h1>
      {#if needsSetup}
        <p class="muted mb-4 text-sm">First run on this computer: create the administrator account (on this machine only).</p>
        <form class="space-y-3" onsubmit={submitBootstrap}>
          <label class="field"><span class="label">Administrator username</span><input class="input" required bind:value={bootstrapName} autocomplete="username" /></label>
          <label class="field"><span class="label">Password (8+ characters)</span><input class="input" type="password" required minlength="8" bind:value={bootstrapCred} autocomplete="new-password" /></label>
          {#if loginError}<p style="color:var(--danger)">{loginError}</p>{/if}
          <button class="btn btn-primary w-full justify-center" disabled={busy} type="submit">Create administrator</button>
        </form>
      {:else}
        <p class="muted mb-4 text-sm">Who is signing in?</p>
        {#if picker.length}
          <div class="mb-3 space-y-1">
            {#each picker as u (u.username)}
              <button
                class="btn w-full justify-start"
                class:btn-primary={selectedUser?.username === u.username}
                onclick={() => { selectedUser = u; credential = ''; }}
              >
                <span class="font-semibold">{u.display_name}</span>
                <span class="muted">{roleLabel(u.role)} · {u.credential_kind}</span>
              </button>
            {/each}
          </div>
          <form class="space-y-3" onsubmit={submitLogin}>
            <label class="field">
              <span class="label">{selectedUser?.credential_kind === 'PIN' ? 'PIN' : 'Password'}</span>
              <input
                class="input" type="password" required bind:value={credential}
                autocomplete="current-password"
                inputmode={selectedUser?.credential_kind === 'PIN' ? 'numeric' : undefined}
                placeholder={selectedUser ? `Credential for ${selectedUser.username}` : ''}
              />
            </label>
            {#if loginError}<p style="color:var(--danger)">{loginError}</p>{/if}
            <button class="btn btn-primary w-full justify-center" disabled={busy || !selectedUser} type="submit">Sign in</button>
          </form>
        {:else}
          <p class="muted text-sm">No users yet, and setup is not available from here. Open the app on the host computer to create the first administrator (setup is loopback-only).</p>
          {#if loginError}<p style="color:var(--danger)">{loginError}</p>{/if}
        {/if}
      {/if}
    </div>
  </div>
{:else if store.user.must_change}
  <div class="flex h-full items-center justify-center p-4">
    <div class="card w-full max-w-md">
      <h1 class="mb-1 text-xl font-semibold">Set a new credential</h1>
      <p class="muted mb-4 text-sm">Signed in as {store.user.username}. Please replace the temporary credential before continuing.</p>
      <form class="space-y-3" onsubmit={submitChange}>
        <label class="field"><span class="label">Current credential</span><input class="input" type="password" required bind:value={curCred} autocomplete="current-password" /></label>
        <label class="field"><span class="label">New credential</span><input class="input" type="password" required bind:value={newCred} autocomplete="new-password" /></label>
        {#if loginError}<p style="color:var(--danger)">{loginError}</p>{/if}
        <button class="btn btn-primary w-full justify-center" disabled={busy} type="submit">Update credential</button>
        <button class="btn w-full justify-center" type="button" onclick={doLogout}>Sign out</button>
      </form>
    </div>
  </div>
{:else}
  <div class="flex h-full">
    <aside class="flex w-60 shrink-0 flex-col border-r" style="background:var(--surface);border-color:var(--border)">
      <div class="px-4 pt-4 pb-2">
        <p class="text-lg font-semibold">{appName}</p>
        <p class="muted text-xs">Signed in · {roleLabel(store.user.role)}</p>
      </div>
      <nav class="flex-1 space-y-0.5 overflow-y-auto px-2 pb-2">
        {#each visibleNav as item (item.screen)}
          <button class="navitem" class:active={store.screen === item.screen} onclick={() => go(item.screen)}>
            <item.icon size={17} /> {item.label}
          </button>
        {/each}
      </nav>
      <div class="border-t px-3 py-3" style="border-color:var(--border)">
        {#if roleCan(store.user.role, 'patients')}
          <button class="btn btn-primary w-full justify-center" onclick={() => go('patients')}><Plus size={15} /> New Patient</button>
        {/if}
        <p class="muted mt-2 truncate text-xs">{store.user.username}</p>
      </div>
    </aside>

    <main class="flex min-w-0 flex-1 flex-col">
      <header
        class="flex h-14 shrink-0 items-center gap-3 border-b px-4"
        style="background:var(--surface);border-color:var(--border)"
      >
        <h1 class="text-base font-semibold">{TITLES[store.screen]}</h1>
        <div class="ml-auto flex items-center gap-3">
          <span class="muted text-sm">{store.user.username} · {roleLabel(store.user.role)}</span>
          <span
            class="flex h-9 w-9 items-center justify-center rounded-full text-sm font-bold"
            style="background:var(--accent);color:var(--accent-ink)"
            title={store.user.username}
          >{initials(store.user.username)}</span>
          <button class="btn" onclick={doLogout}>Log out</button>
        </div>
      </header>

      {#if !store.online}
        <div class="flex items-center gap-2 px-4 py-2 text-sm" style="background:var(--surface2);color:var(--danger)">
          <WifiOff size={15} /> Disconnected from the host — showing last loaded data. Changes will fail until it reconnects.
        </div>
      {/if}
      {#if store.toast}
        <div
          class="px-4 py-2 text-sm"
          style="background:var(--surface2);color:{store.toastKind === 'err' ? 'var(--danger)' : 'var(--accent)'}"
        >{store.toast}</div>
      {/if}

      <div class="min-h-0 flex-1 overflow-y-auto p-4">
        {#key store.screen}
          {#if store.screen === 'dashboard'}<Dashboard />
          {:else if store.screen === 'patients'}<Patients />
          {:else if store.screen === 'queue'}<Queue />
          {:else if store.screen === 'consultation'}<Consultation />
          {:else if store.screen === 'pharmacy'}<Pharmacy />
          {:else if store.screen === 'laboratory'}<Laboratory />
          {:else if store.screen === 'billing'}<Billing />
          {:else if store.screen === 'accounts'}<Accounts />
          {:else if store.screen === 'staff'}<Staff />
          {:else if store.screen === 'payroll'}<Payroll />
          {:else if store.screen === 'users'}<Users />
          {:else if store.screen === 'network'}<Network />
          {:else if store.screen === 'settings'}<Settings />
          {/if}
        {/key}
      </div>
    </main>
  </div>
{/if}
