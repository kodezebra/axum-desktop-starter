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
  import { DropdownMenu } from 'bits-ui';
  import Button from './lib/components/ui/Button.svelte';
  import Field from './lib/components/ui/Field.svelte';
  import { onChange } from './lib/realtime';
  import { applyTheme, dismissToast, go, roleCan, roleLabel, showToast, store, type Screen } from './lib/store.svelte';
  import Menu from './lib/components/ui/Menu.svelte';
  import Logo from './lib/components/Logo.svelte';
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
    Activity, Bell, Building2, ChevronDown, CircleCheck, FlaskConical, IdCard, KeyRound,
    LayoutGrid, ListOrdered, LogIn, LogOut, Network as NetworkIcon, Pill, Plus, Receipt,
    RotateCcw, Settings as SettingsIcon, Stethoscope, TriangleAlert, Users as UsersIcon, Wallet,
    WifiOff, X,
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

  const NAV: { screen: Screen; label: string; icon: typeof Activity; area?: string; group: string }[] = [
    { screen: 'dashboard', label: 'Overview', icon: LayoutGrid, group: '' },
    { screen: 'patients', label: 'Patients', icon: UsersIcon, area: 'patients', group: 'Front desk' },
    { screen: 'queue', label: 'Queue', icon: ListOrdered, area: 'queue', group: 'Front desk' },
    { screen: 'consultation', label: 'Consultation', icon: Stethoscope, area: 'consultation', group: 'Clinical' },
    { screen: 'pharmacy', label: 'Pharmacy', icon: Pill, area: 'pharmacy', group: 'Clinical' },
    { screen: 'laboratory', label: 'Laboratory', icon: FlaskConical, area: 'laboratory', group: 'Clinical' },
    { screen: 'billing', label: 'Billing & Finance', icon: Receipt, area: 'billing', group: 'Finance' },
    { screen: 'accounts', label: 'Accounts', icon: Building2, area: 'accounts', group: 'Finance' },
    { screen: 'payroll', label: 'Payroll', icon: Wallet, area: 'payroll', group: 'Finance' },
    { screen: 'staff', label: 'Staff', icon: IdCard, area: 'staff', group: 'Administration' },
    { screen: 'users', label: 'Users', icon: KeyRound, area: 'users', group: 'Administration' },
    { screen: 'network', label: 'Network', icon: NetworkIcon, group: 'Administration' },
    { screen: 'settings', label: 'Settings', icon: SettingsIcon, group: 'Administration' },
  ];
  const NAV_GROUPS = ['Front desk', 'Clinical', 'Finance', 'Administration'];
  const TITLES: Record<Screen, string> = {
    dashboard: 'Overview', patients: 'Patients', queue: 'Appointments & Queue',
    consultation: 'Consultation', pharmacy: 'Pharmacy', laboratory: 'Laboratory',
    billing: 'Billing & Finance', accounts: 'Company Accounts', staff: 'Staff',
    payroll: 'Payroll', users: 'Users', network: 'Network', settings: 'Settings',
  };
  const SUBTITLES: Record<Screen, string> = {
    dashboard: "Today's activity, queues and exceptions",
    patients: 'Register patients and view records',
    queue: 'Appointments and the waiting queue',
    consultation: 'Encounters, vitals, notes and orders',
    pharmacy: 'Prescriptions and dispensing',
    laboratory: 'Orders, samples and results',
    billing: 'Invoices, payments and receipts',
    accounts: 'Company accounts and balances',
    staff: 'Staff records',
    payroll: 'Payroll runs and previews',
    users: 'Application users and access',
    network: 'Host, diagnostics and service control',
    settings: 'Appearance, data and diagnostics',
  };
  const visibleNav = $derived(
    NAV.filter((n) => !n.area || roleCan(store.user?.role, n.area)),
  );
  const visibleGroups = $derived(
    NAV_GROUPS.map((label) => ({ label, items: visibleNav.filter((n) => n.group === label) })).filter(
      (g) => g.items.length > 0,
    ),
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
    // Coalesce bursts of change events into one refetch round instead of
    // queueing a reload per event behind the single DB lock.
    let timer: number | undefined;
    const stop = onChange(
      () => {
        window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          store.refreshTick += 1;
        }, 250);
      },
      (online) => {
        store.online = online;
      },
    );
    return () => {
      window.clearTimeout(timer);
      stop();
    };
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

<style>
  .login-card {
    padding: 28px;
  }
  /* Short viewports (small laptop windows, landscape phones, the
     in-app zoom): compact the card so sign-in fits without scrolling
     wherever possible; the scroll-safe centering above covers the rest. */
  @media (max-height: 640px) {
    .login-card {
      padding: 18px 20px;
    }
    .login-users button {
      padding-top: 3px;
      padding-bottom: 3px;
    }
    .login-users button > span:first-child {
      height: 28px;
      width: 28px;
    }
  }
</style>

{#if !booted}
  <div class="flex h-full flex-col items-center justify-center gap-4">
    <Logo size={56} animated />
    <p class="muted">Starting {appName}…</p>
  </div>
{:else if !store.user}
  <div class="grid h-full lg:grid-cols-2">
    <!-- Brand panel (large screens) -->
    <div
      class="relative hidden flex-col justify-between overflow-hidden p-10 text-white lg:flex"
      style="background: radial-gradient(620px 420px at 18% 12%, rgba(255,138,61,0.28), transparent 60%), radial-gradient(560px 560px at 92% 92%, rgba(56,89,199,0.35), transparent 62%), linear-gradient(160deg, #22304f, #0b1220 72%);"
    >
      <div class="relative z-10 flex items-center gap-3">
        <Logo size={52} animated />
        <div>
          <p class="text-xl font-bold leading-tight">{appName}</p>
          <p class="text-sm text-white/60">Clinic</p>
        </div>
      </div>
      <div class="relative z-10 max-w-md">
        <h2 class="text-3xl/tight font-bold xl:text-4xl/tight">Care, in one place.</h2>
        <p class="mt-3 text-white/70">
          Patients, triage, consultation, pharmacy, lab and billing — in one local-first app
          that keeps working on your network, even when the internet doesn’t.
        </p>
        <div class="mt-6 hidden flex-wrap gap-2 xl:flex">
          {#each ['Local-first', 'Works offline on LAN', 'Role-based access'] as pill (pill)}
            <span class="rounded-full border border-white/20 bg-white/10 px-3 py-1 text-xs font-semibold text-white/85">{pill}</span>
          {/each}
        </div>
      </div>
      <p class="relative z-10 text-xs text-white/45">Your data stays on this network — no cloud account, no internet required.</p>
      <div class="pointer-events-none absolute -bottom-16 -right-16 rotate-6 opacity-[0.07]" aria-hidden="true">
        <Logo size={280} />
      </div>
    </div>

    <!-- Sign-in form. Margin-auto centering (not items-center) so a
         too-tall card top-aligns and scrolls instead of clipping its top. -->
    <div class="flex overflow-y-auto p-4 sm:p-8">
      <div class="m-auto w-full max-w-md">
        <div class="mb-5 flex items-center gap-3 lg:hidden">
          <Logo size={46} animated />
          <div>
            <p class="text-lg font-bold leading-tight">{appName}</p>
            <p class="muted text-xs">Clinic</p>
          </div>
        </div>
        <div class="card login-card shadow-xl">
          <h1 class="mb-1 text-2xl font-bold">{needsSetup ? 'Create the administrator' : 'Welcome back'}</h1>
          {#if needsSetup}
            <p class="muted mb-5 text-sm">First run on this computer: create the administrator account (on this machine only).</p>
            <form class="space-y-3" onsubmit={submitBootstrap}>
              <Field label="Administrator username" forId="ap-administrator-username" required><input id="ap-administrator-username" class="input" required bind:value={bootstrapName} autocomplete="username" /></Field>
              <Field label="Password (8+ characters)" forId="ap-password-8-characters" required><input id="ap-password-8-characters" class="input" type="password" required minlength="8" bind:value={bootstrapCred} autocomplete="new-password" /></Field>
              {#if loginError}<p class="text-danger">{loginError}</p>{/if}
              <Button variant="primary" disabled={busy} type="submit" class="w-full justify-center">Create administrator</Button>
            </form>
          {:else}
            <p class="muted mb-4 text-sm">Who is signing in? Pick your name, then enter your credential.</p>
            {#if picker.length}
              <div class="login-users mb-4 space-y-1.5">
                {#each picker as u (u.username)}
                  <button
                    class="btn w-full justify-start gap-3 px-3 py-2"
                    class:btn-primary={selectedUser?.username === u.username}
                    onclick={() => { selectedUser = u; credential = ''; }}
                  >
                    <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-xs font-bold {selectedUser?.username === u.username ? 'bg-white/25' : 'bg-accent-soft text-accent-ink-text'}" aria-hidden="true">{initials(u.display_name)}</span>
                    <span class="min-w-0 text-left leading-tight">
                      <span class="block truncate font-semibold">{u.display_name}</span>
                      <span class="block text-xs opacity-75">{roleLabel(u.role)} · {u.credential_kind}</span>
                    </span>
                  </button>
                {/each}
              </div>
              <form class="space-y-3" onsubmit={submitLogin}>
                <Field label={selectedUser?.credential_kind === 'PIN' ? 'PIN' : 'Password'} forId="ap-field" required>
                  <input id="ap-field"
                    class="input" type="password" required bind:value={credential}
                    autocomplete="current-password"
                    inputmode={selectedUser?.credential_kind === 'PIN' ? 'numeric' : undefined}
                    placeholder={selectedUser ? `Credential for ${selectedUser.username}` : ''}
                  />
                </Field>
                {#if loginError}<p class="text-danger">{loginError}</p>{/if}
                <Button variant="primary" disabled={busy || !selectedUser} type="submit" class="w-full justify-center"><LogIn size={15} aria-hidden="true" /> Sign in</Button>
              </form>
            {:else}
              <p class="muted text-sm">No users yet, and setup is not available from here. Open the app on the host computer to create the first administrator (setup is loopback-only).</p>
              {#if loginError}<p class="text-danger">{loginError}</p>{/if}
            {/if}
          {/if}
        </div>
        <p class="muted mt-4 text-center text-xs">{appName} Clinic · Local-first — your data stays on this network.</p>
      </div>
    </div>
  </div>
{:else if store.user.must_change}
  <div class="flex h-full overflow-y-auto p-4">
    <div class="card m-auto w-full max-w-md">
      <div class="mb-3 flex items-center gap-3">
        <Logo size={40} />
        <h1 class="text-xl font-bold">Set a new credential</h1>
      </div>
      <p class="muted mb-4 text-sm">Signed in as {store.user.username}. Please replace the temporary credential before continuing.</p>
      <form class="space-y-3" onsubmit={submitChange}>
        <Field label="Current credential" forId="ap-current-credential" required><input id="ap-current-credential" class="input" type="password" required bind:value={curCred} autocomplete="current-password" /></Field>
        <Field label="New credential" forId="ap-new-credential" required><input id="ap-new-credential" class="input" type="password" required bind:value={newCred} autocomplete="new-password" /></Field>
        {#if loginError}<p class="text-danger">{loginError}</p>{/if}
        <Button variant="primary" disabled={busy} type="submit" class="w-full justify-center">Update credential</Button>
        <Button type="button" onclick={doLogout} class="w-full justify-center">Sign out</Button>
      </form>
    </div>
  </div>
{:else}
  <div class="flex h-full">
    <a href="#main-content" class="skip-link">Skip to main content</a>
    <aside class="flex w-[68px] shrink-0 flex-col border-r lg:w-60 bg-surface border-border" aria-label="Application sidebar">
      <div class="flex items-center gap-2.5 px-3 pt-4 pb-3 lg:px-4">
        <Logo size={36} />
        <div class="hidden min-w-0 lg:block">
          <p class="truncate font-semibold">{appName}</p>
          <p class="muted truncate text-xs">Signed in · {roleLabel(store.user.role)}</p>
        </div>
      </div>
      <nav class="flex-1 overflow-y-auto px-2 pb-2" aria-label="Primary">
        {#each visibleNav.filter((n) => n.group === '') as item (item.screen)}
          <button class="navitem justify-center lg:justify-start" class:active={store.screen === item.screen} aria-current={store.screen === item.screen ? 'page' : undefined} title={item.label} onclick={() => go(item.screen)}>
            <item.icon size={17} aria-hidden="true" /> <span class="hidden lg:inline">{item.label}</span>
          </button>
        {/each}
        {#each visibleGroups as group (group.label)}
          <p class="navgroup hidden lg:block">{group.label}</p>
          {#each group.items as item (item.screen)}
            <button class="navitem justify-center lg:justify-start" class:active={store.screen === item.screen} aria-current={store.screen === item.screen ? 'page' : undefined} title={item.label} onclick={() => go(item.screen)}>
              <item.icon size={17} aria-hidden="true" /> <span class="hidden lg:inline">{item.label}</span>
            </button>
          {/each}
        {/each}
      </nav>
      <div class="border-t px-2 py-3 lg:px-3 border-border">
        {#if roleCan(store.user.role, 'patients')}
          <Button variant="primary" label="New Patient" title="New Patient" onclick={() => go('patients')} class="w-full justify-center"><Plus size={15} aria-hidden="true" /> <span class="hidden lg:inline">New Patient</span></Button>
        {/if}
        <p class="muted mt-2 hidden truncate text-xs lg:block">{store.user.username}</p>
      </div>
    </aside>

    <main class="flex min-w-0 flex-1 flex-col">
      <header
        class="flex h-14 shrink-0 items-center gap-3 border-b px-3 lg:px-4 bg-surface border-border"
      >
        <div class="min-w-0">
          <h1 class="truncate text-base font-semibold">{TITLES[store.screen]}</h1>
          <p class="muted hidden truncate text-xs md:block">{SUBTITLES[store.screen]}</p>
        </div>
        {#if store.patient && store.screen !== 'consultation' && store.screen !== 'patients' && roleCan(store.user.role, 'consultation')}
          <button
            class="ml-2 hidden items-center gap-1.5 rounded-full border px-2.5 py-1 text-sm lg:flex border-border bg-surface-2"
            title="Open patient in Consultation"
            onclick={() => go('consultation')}
          >
            <span class="font-semibold">{store.patient.patient_number}</span>
            <span class="max-w-40 truncate">{store.patient.first_name} {store.patient.last_name}</span>
            {#if store.patient.allergies}<span class="flex items-center gap-0.5 font-semibold text-danger"><TriangleAlert size={12} aria-hidden="true" /> Allergy</span>{/if}
          </button>
        {/if}
        <div class="ml-auto flex items-center gap-2">
          <span
            class="hidden items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-semibold sm:flex"
            style="border-color:{store.online ? 'var(--success)' : 'var(--danger)'};color:{store.online ? 'var(--success)' : 'var(--danger)'}"
            role="status"
          >
            <span class="h-2 w-2 rounded-full bg-current" aria-hidden="true"></span>
            {store.online ? 'Online' : 'Offline'}
          </span>
          <Menu triggerClass="btn relative px-2" triggerLabel="Notifications" triggerTitle="Notifications" contentClass="w-80 max-w-[92vw]">
            {#snippet trigger()}
              <Bell size={17} aria-hidden="true" />
              {#if !store.online || store.toasts.length > 0}
                <span class="absolute top-1 right-1 h-2 w-2 rounded-full bg-danger" aria-hidden="true"></span>
              {/if}
            {/snippet}
            <p class="px-2 pt-1 pb-1 text-sm font-semibold">Notifications</p>
            {#if !store.online}
              <div class="menu-note text-danger"><WifiOff size={15} aria-hidden="true" /> <span>Disconnected from the host. Showing last loaded data; changes will fail until it reconnects.</span></div>
            {:else}
              <div class="menu-note text-success"><CircleCheck size={15} aria-hidden="true" /> <span>Connected to the host.</span></div>
            {/if}
            {#if store.toasts.length > 0}
              {@const t = store.toasts[store.toasts.length - 1]}
              <div class="menu-note" class:text-danger={t.kind === 'err'} class:text-accent-ink-text={t.kind === 'ok'}>
                {#if t.kind === 'err'}<TriangleAlert size={15} aria-hidden="true" />{:else}<CircleCheck size={15} aria-hidden="true" />{/if}
                <span>{t.message}</span>
              </div>
            {:else if store.online}
              <div class="menu-note muted"><span>No new notifications.</span></div>
            {/if}
            <DropdownMenu.Separator class="menu-separator" />
            <DropdownMenu.Item class="menu-item" onSelect={() => go('settings')}>
              <SettingsIcon size={15} aria-hidden="true" /> Open settings
            </DropdownMenu.Item>
          </Menu>
          <Menu triggerClass="btn px-2" triggerLabel="Account menu for {store.user.username}" triggerTitle={store.user.username} contentClass="w-56">
            {#snippet trigger()}
              <span class="flex h-7 w-7 items-center justify-center rounded-full text-xs font-bold bg-accent text-accent-ink" aria-hidden="true">{initials(store.user?.username ?? '?')}</span>
              <span class="hidden text-sm font-medium md:inline">{store.user?.username}</span>
              <ChevronDown size={14} class="muted" aria-hidden="true" />
            {/snippet}
            <div class="border-b border-border px-3 py-2">
              <p class="truncate text-sm font-semibold">{store.user.username}</p>
              <p class="muted text-xs">{roleLabel(store.user.role)}</p>
            </div>
            <DropdownMenu.Item class="menu-item" onSelect={() => go('settings')}>
              <SettingsIcon size={15} aria-hidden="true" /> Settings
            </DropdownMenu.Item>
            <DropdownMenu.Item class="menu-item" onSelect={() => void doLogout()}>
              <LogOut size={15} aria-hidden="true" /> Log out
            </DropdownMenu.Item>
          </Menu>
        </div>
      </header>

      {#if !store.online}
        <div class="flex items-center gap-2 px-4 py-2 text-sm bg-surface-2 text-danger" role="status">
          <WifiOff size={15} aria-hidden="true" /> Disconnected from the host — showing last loaded data. Changes will fail until it reconnects.
        </div>
      {/if}
      <div class="pointer-events-none fixed right-4 bottom-4 z-[60] w-[min(92vw,380px)] space-y-2" aria-live="polite">
        {#each store.toasts as t (t.id)}
          <div
            class="card pointer-events-auto flex items-start gap-2 border-l-4 shadow-xl"
            class:border-l-success={t.kind === 'ok'}
            class:border-l-danger={t.kind === 'err'}
            role={t.kind === 'err' ? 'alert' : 'status'}
          >
            <span class="mt-0.5 shrink-0" class:text-success={t.kind === 'ok'} class:text-danger={t.kind === 'err'} aria-hidden="true">
              {#if t.kind === 'err'}<TriangleAlert size={16} />{:else}<CircleCheck size={16} />{/if}
            </span>
            <span class="min-w-0 flex-1 text-sm">{t.message}</span>
            {#if t.undo}
              <Button variant="ghost" size="sm" onclick={() => { t.undo?.(); dismissToast(t.id); }}><RotateCcw size={13} aria-hidden="true" /> Undo</Button>
            {/if}
            <Button variant="ghost" size="sm" label="Dismiss notification" onclick={() => dismissToast(t.id)} class="px-1"><X size={14} aria-hidden="true" /></Button>
          </div>
        {/each}
      </div>

      <div id="main-content" tabindex="-1" class="min-h-0 flex-1 overflow-y-auto p-4 xl:p-6">
        <div class="mx-auto w-full max-w-[1600px]">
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
      </div>
    </main>
  </div>
{/if}
