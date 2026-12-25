<script lang="ts">
  import {
    authStatus,
    bootstrapAdmin,
    changeCredential,
    getHealth,
    login,
    logout as apiLogout,
    me,
  } from './lib/api';
  import { DropdownMenu } from 'bits-ui';
  import Button from './lib/components/ui/Button.svelte';
  import Field from './lib/components/ui/Field.svelte';
  import { onChange } from './lib/realtime';
  import { setQueryClientContext } from '@tanstack/svelte-query';
  import { queryClient, invalidateForEntities } from './lib/queryClient';

  setQueryClientContext(queryClient);
  import { applyTheme, dismissToast, go, roleCan, roleLabel, showToast, store, type Screen } from './lib/store.svelte';
  import Menu from './lib/components/ui/Menu.svelte';
  import Logo from './lib/components/Logo.svelte';
  // Screens load lazily (one chunk each): the shell stays small so
  // first paint on modest clinic hardware isn't gated on every
  // workspace's code. Chunks are cached after first load; a failed
  // chunk (e.g. stale index after a redeploy) offers a reload, which
  // refetches the no-cache index.html.
  import type { Component } from 'svelte';
  const SCREEN_LOADERS: Record<Screen, () => Promise<{ default: Component }>> = {
    dashboard: () => import('./screens/Dashboard.svelte'),
    patients: () => import('./screens/Patients.svelte'),
    queue: () => import('./screens/Queue.svelte'),
    consultation: () => import('./screens/Consultation.svelte'),
    pharmacy: () => import('./screens/Pharmacy.svelte'),
    laboratory: () => import('./screens/Laboratory.svelte'),
    billing: () => import('./screens/Billing.svelte'),
    accounts: () => import('./screens/Accounts.svelte'),
    staff: () => import('./screens/Staff.svelte'),
    payroll: () => import('./screens/Payroll.svelte'),
    users: () => import('./screens/Users.svelte'),
    references: () => import('./screens/ReferenceLibrary.svelte'),
    network: () => import('./screens/Network.svelte'),
    settings: () => import('./screens/Settings.svelte'),
    help: () => import('./screens/Help.svelte'),
  };
  const screenCache = new Map<Screen, Promise<{ default: Component }>>();
  function loadScreenComponent(screen: Screen) {
    let pending = screenCache.get(screen);
    if (!pending) {
      pending = SCREEN_LOADERS[screen]();
      screenCache.set(screen, pending);
    }
    return pending;
  }
  let activeScreen = $state<{ screen: Screen; component: Component } | null>(null);
  let screenError = $state(false);
  $effect(() => {
    const screen = store.screen;
    screenError = false;
    void loadScreenComponent(screen)
      .then((mod) => {
        if (store.screen === screen) activeScreen = { screen, component: mod.default };
      })
      .catch(() => {
        screenCache.delete(screen);
        if (store.screen === screen) screenError = true;
      });
  });
  import {
    Activity, Bell, BookOpen, Building2, ChevronDown, CircleCheck, FlaskConical, IdCard, KeyRound,
    LayoutGrid, ListOrdered, LogIn, LogOut, Menu as MenuIcon, Network as NetworkIcon, PanelLeft, Pill, Plus, Receipt,
    RotateCcw, Settings as SettingsIcon, Stethoscope, TriangleAlert, Users as UsersIcon, Wallet,
    WifiOff, X,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';

  let booted = $state(false);
  let needsSetup = $state(false);
  let loginName = $state('');
  let credential = $state('');
  let loginError = $state('');
  let busy = $state(false);
  let appName = $state('Dr Oryx');
  let newCred = $state('');
  let curCred = $state('');
  let bootstrapName = $state('');
  let bootstrapCred = $state('');
  let navOpen = $state(false);

  $effect(() => {
    if (!navOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') navOpen = false;
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // '?' or Ctrl/Cmd+/ opens help from anywhere (not while typing).
  $effect(() => {
    if (!store.user) return;
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const editable = !!target?.closest('input, textarea, select, [contenteditable="true"]');
      if ((e.ctrlKey || e.metaKey) && e.key === '/') {
        e.preventDefault();
        go('help', store.helpSlug);
      } else if (e.key === '?' && !editable) {
        e.preventDefault();
        go('help', store.helpSlug);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const NAV: { screen: Screen; label: string; icon: typeof Activity; area?: string; group: string }[] = [
    { screen: 'dashboard', label: 'Overview', icon: LayoutGrid, group: '' },
    { screen: 'patients', label: 'Patients', icon: UsersIcon, area: 'patients', group: 'Front desk' },
    { screen: 'queue', label: 'Queue', icon: ListOrdered, area: 'queue', group: 'Front desk' },
    { screen: 'consultation', label: 'Consultation', icon: Stethoscope, area: 'consultation', group: 'Clinical' },
    { screen: 'pharmacy', label: 'Pharmacy', icon: Pill, area: 'pharmacy', group: 'Clinical' },
    { screen: 'laboratory', label: 'Laboratory & Imaging', icon: FlaskConical, area: 'laboratory', group: 'Clinical' },
    { screen: 'references', label: 'Reference Library', icon: BookOpen, area: 'references', group: 'Clinical' },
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
    consultation: 'Consultation', pharmacy: 'Pharmacy', laboratory: 'Laboratory & Imaging',
    billing: 'Billing & Finance', accounts: 'Company Accounts', staff: 'Staff',
    payroll: 'Payroll', users: 'Users', references: 'Reference Library',
    network: 'Network', settings: 'Settings', help: 'Help & manual',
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
    references: 'Standard, facility and custom clinical references',
    network: 'Host, diagnostics and service control',
    settings: 'Appearance, data and diagnostics',
    help: 'Guides for everyday tasks, plus the full manual',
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
      document.title = appName;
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
    // Direct /help/<slug> visits (bookmarks, links shared with staff):
    // signed-in users land in the app's Help screen; signed-out
    // visitors get the public help view (sign-in help, no patient data).
    const helpMatch = location.pathname.match(/^\/help(?:\/([^/]+))?\/?$/);
    if (helpMatch) {
      store.screen = 'help';
      store.helpSlug = helpMatch[1] ?? '';
      store.publicHelp = !store.user;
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
    const onPop = () => {
      const m = location.pathname.match(/^\/help(?:\/([^/]+))?\/?$/);
      if (m) {
        store.screen = 'help';
        store.helpSlug = m[1] ?? '';
        store.publicHelp = !store.user;
      } else if (store.screen === 'help') {
        store.screen = 'dashboard';
        store.publicHelp = false;
      }
    };
    window.addEventListener('popstate', onPop);
    return () => {
      window.removeEventListener('auth-expired', onExpired);
      window.removeEventListener('popstate', onPop);
    };
  });

  $effect(() => {
    void store.screen;
    navOpen = false;
  });

  $effect(() => {
    if (!store.user) return;
    // Coalesce bursts of change events into one invalidation round
    // instead of queueing a reload per event behind the single DB
    // lock. TanStack Query owns refetching: the central entity →
    // query-key mapping invalidates only affected screens' queries.
    let timer: number | undefined;
    const pendingEntities = new Set<string>();
    const stop = onChange(
      (ev) => {
        pendingEntities.add(ev.entity || '*');
        window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          invalidateForEntities([...pendingEntities]);
          pendingEntities.clear();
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
    if (!loginName.trim()) return;
    busy = true;
    loginError = '';
    try {
      const result = await login(loginName.trim(), credential);
      store.user = result;
      store.publicHelp = false;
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
      store.publicHelp = false;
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
    // Land the next sign-in on the dashboard: inheriting the previous
    // user's screen can strand a differently-roled login on a
    // workspace it cannot access (e.g. admin's Users → reception).
    store.screen = 'dashboard';
    store.publicHelp = false;
    store.helpSlug = '';
    if (location.pathname.startsWith('/help')) history.pushState(null, '', '/');
    await boot();
  }

  const initials = (name: string) =>
    name.split(/[\s_.-]+/).filter(Boolean).slice(0, 2).map((p) => p[0]?.toUpperCase()).join('') || '?';
</script>

{#snippet wordmark()}
  {@const parts = appName.split(' ')}
  {#if parts.length > 1}{parts.slice(0, -1).join(' ')} <span class="brand-accent">{parts.at(-1)}</span>{:else}{appName}{/if}
{/snippet}

<style>
  /* Sidebar modes (Gemini-style): at md+ the sidebar rests as a 68px
     icon rail; its menu button opens the labelled panel as a temporary
     overlay that never pushes content. Below md there is no rail —
     the header hamburger opens the same panel as an off-canvas drawer
     (visibility keeps the closed drawer out of the tab order). */
  @media (max-width: 767px) {
    .app-sidebar {
      position: fixed;
      top: 0;
      bottom: 0;
      left: 0;
      z-index: 40;
      width: 15rem;
      visibility: hidden;
      transform: translateX(-105%);
      transition: transform 0.2s ease, visibility 0s 0.2s;
      box-shadow: 0 0 40px rgb(0 0 0 / 0.25);
    }
    .app-sidebar.open {
      visibility: visible;
      transform: none;
      transition: transform 0.2s ease;
    }
  }
  @media (min-width: 768px) {
    .app-sidebar {
      width: 68px;
    }
    .app-sidebar.open {
      position: fixed;
      top: 0;
      bottom: 0;
      left: 0;
      z-index: 40;
      width: 15rem;
      box-shadow: 0 0 40px rgb(0 0 0 / 0.25);
    }
    .app-sidebar:not(.open) .nav-label,
    .app-sidebar:not(.open) .sidebar-word,
    .app-sidebar:not(.open) .sidebar-user,
    .app-sidebar:not(.open) .navgroup {
      display: none !important;
    }
    .app-sidebar:not(.open) .navitem {
      justify-content: center;
    }
    .app-sidebar:not(.open) .sidebar-head {
      flex-direction: column;
      justify-content: center;
      padding-right: 0;
      padding-left: 0;
    }
  }
  .login-card {
    padding: 28px;
  }
  /* Wordmark: "Dr" in the current text colour, "Oryx" in the accent.
     On the dark login brand panel the bright brand orange is used
     instead of the palette's text-accent (too dark on navy). */
  .brand-accent {
    color: var(--accent-ink-text);
  }
  .login-brand .brand-accent {
    color: #ff8a3d;
  }
  /* Short viewports (small laptop windows, landscape phones, the
     in-app zoom): compact the card so sign-in fits without scrolling
     wherever possible; the scroll-safe centering above covers the rest. */
  @media (max-height: 640px) {
    .login-card {
      padding: 18px 20px;
    }
  }
</style>

{#if !booted}
  <div class="flex h-full flex-col items-center justify-center gap-4">
    <Logo size={56} animated />
    <p class="muted">Starting {@render wordmark()}…</p>
  </div>
{:else if !store.user && store.publicHelp}
  <div class="h-full overflow-y-auto p-4 sm:p-6">
    <div class="mx-auto w-full max-w-6xl">
      {#if activeScreen?.screen === 'help'}
        {@const HelpComponent = activeScreen.component}
        <HelpComponent />
      {:else}
        <p class="muted">Loading help…</p>
      {/if}
    </div>
  </div>
{:else if !store.user}
  <div class="grid h-full lg:grid-cols-2">
    <!-- Brand panel (large screens) -->
    <div
      class="login-brand relative hidden flex-col justify-between overflow-hidden p-10 text-white lg:flex"
      style="background: radial-gradient(620px 420px at 18% 12%, rgba(255,138,61,0.28), transparent 60%), radial-gradient(560px 560px at 92% 92%, rgba(56,89,199,0.35), transparent 62%), linear-gradient(160deg, #22304f, #0b1220 72%);"
    >
      <div class="relative z-10 flex items-center gap-3">
        <Logo size={52} animated />
        <div>
          <p class="text-xl font-bold leading-tight">{@render wordmark()}</p>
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
            <p class="text-lg font-bold leading-tight">{@render wordmark()}</p>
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
            <p class="muted mb-4 text-sm">Sign in with your username and password or PIN.</p>
            <form class="space-y-3" onsubmit={submitLogin}>
              <Field label="Username" forId="ap-username" required>
                <input id="ap-username" class="input" type="text" required bind:value={loginName} autocomplete="username" placeholder="e.g. reception1" />
              </Field>
              <Field label="Password / PIN" forId="ap-field" required>
                <input id="ap-field"
                  class="input" type="password" required bind:value={credential}
                  autocomplete="current-password"
                  placeholder="Your password or PIN"
                />
              </Field>
              {#if loginError}<p class="text-danger">{loginError}</p>{/if}
              <Button variant="primary" disabled={busy || !loginName.trim()} type="submit" class="w-full justify-center"><LogIn size={15} aria-hidden="true" /> Sign in</Button>
            </form>
          {/if}
        </div>
        <div class="mt-3 text-center">
          <Button variant="ghost" size="sm" onclick={() => { store.publicHelp = true; go('help', 'signing-in'); }}><BookOpen size={14} aria-hidden="true" /> Need help signing in? Open the help guide</Button>
        </div>
        <p class="muted mt-4 text-center text-xs">{@render wordmark()} Clinic · Local-first — your data stays on this network.</p>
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
    {#if navOpen}<button type="button" class="fixed inset-0 z-30 bg-black/50 md:bg-transparent" aria-label="Close navigation" onclick={() => (navOpen = false)}></button>{/if}
    <aside class="app-sidebar {navOpen ? 'open' : ''} flex shrink-0 flex-col border-r bg-surface border-border" aria-label="Application sidebar">
      <div class="sidebar-head flex items-center gap-2.5 px-3 pt-4 pb-3 lg:px-4">
        <button type="button" class="btn min-h-10 min-w-10 shrink-0 px-2" aria-label={navOpen ? 'Close navigation' : 'Open navigation'} aria-expanded={navOpen} onclick={() => (navOpen = !navOpen)}><MenuIcon size={18} aria-hidden="true" /></button>
        <Logo size={36} />
        <div class="sidebar-word min-w-0">
          <p class="truncate font-semibold">{@render wordmark()}</p>
          <p class="muted truncate text-xs">Signed in · {roleLabel(store.user.role)}</p>
        </div>
      </div>
      <nav class="flex-1 overflow-y-auto px-2 pb-2" aria-label="Primary">
        {#each visibleNav.filter((n) => n.group === '') as item (item.screen)}
          <button class="navitem" class:active={store.screen === item.screen} aria-current={store.screen === item.screen ? 'page' : undefined} title={item.label} onmouseenter={() => void loadScreenComponent(item.screen)} onfocus={() => void loadScreenComponent(item.screen)} onclick={() => go(item.screen)}>
            <item.icon size={17} aria-hidden="true" /> <span class="nav-label">{item.label}</span>
          </button>
        {/each}
        {#each visibleGroups as group (group.label)}
          <p class="navgroup">{group.label}</p>
          {#each group.items as item (item.screen)}
            <button class="navitem" class:active={store.screen === item.screen} aria-current={store.screen === item.screen ? 'page' : undefined} title={item.label} onmouseenter={() => void loadScreenComponent(item.screen)} onfocus={() => void loadScreenComponent(item.screen)} onclick={() => go(item.screen)}>
              <item.icon size={17} aria-hidden="true" /> <span class="nav-label">{item.label}</span>
            </button>
          {/each}
        {/each}
      </nav>
      <div class="border-t px-2 py-3 lg:px-3 border-border">
        {#if roleCan(store.user.role, 'patients')}
          <Button variant="primary" label="New Patient" title="New Patient" onclick={() => go('patients')} class="w-full justify-center"><Plus size={15} aria-hidden="true" /> <span class="nav-label">New Patient</span></Button>
        {/if}
        <Button title="Help & manual" onclick={() => go('help', store.helpSlug)} class="mt-2 w-full justify-center"><BookOpen size={15} aria-hidden="true" /> <span class="nav-label">Help &amp; manual</span></Button>
        <p class="sidebar-user muted mt-2 truncate text-xs">{store.user.username}</p>
      </div>
    </aside>

    <main class="flex min-w-0 flex-1 flex-col">
      <header
        class="flex h-14 shrink-0 items-center gap-3 border-b px-3 lg:px-4 bg-surface border-border"
      >
        <button type="button" class="btn shrink-0 px-2 md:hidden" aria-label="Open navigation" onclick={() => (navOpen = true)}><MenuIcon size={18} aria-hidden="true" /></button>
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
            <span class="max-w-40 truncate font-medium">{store.patient.first_name} {store.patient.last_name}</span>
            <span class="muted text-xs">{store.patient.patient_number}</span>
            {#if store.patient.allergies}<span class="flex items-center gap-0.5 font-semibold text-danger"><TriangleAlert size={12} aria-hidden="true" /> Allergy</span>{/if}
          </button>
        {/if}
        <div class="ml-auto flex items-center gap-2">
          <button type="button" class="btn px-2 sm:px-3" aria-label="Help and user manual" title="Help &amp; user manual (Ctrl+/)" onclick={() => go('help', store.helpSlug)}><BookOpen size={17} aria-hidden="true" /> <span class="hidden sm:inline">Help</span></button>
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
            <DropdownMenu.Item class="menu-item" onSelect={() => go('help', store.helpSlug)}>
              <BookOpen size={15} aria-hidden="true" /> Help &amp; manual
            </DropdownMenu.Item>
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

      <div id="main-content" tabindex="-1" class="min-h-0 flex-1 overflow-y-auto overflow-x-clip p-4 xl:p-6">
        <div class="mx-auto w-full max-w-[1600px] @container/main">
        {#key store.screen}
          {#if screenError}
            <div class="card text-danger">
              <p>Couldn’t load this screen — the app may have been updated.</p>
              <Button class="mt-2" onclick={() => window.location.reload()}>Reload app</Button>
            </div>
          {:else if activeScreen?.screen === store.screen}
            {@const ScreenComponent = activeScreen.component}
            <ScreenComponent />
          {:else}
            <p class="muted">Loading…</p>
          {/if}
        {/key}
        </div>
      </div>
    </main>
  </div>
{/if}
