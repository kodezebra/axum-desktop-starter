<script lang="ts">
  import {
    authStatus,
    bootstrapAdmin,
    changeCredential,
    dashboard,
    getHealth,
    login,
    logout as apiLogout,
    me,
  } from './lib/api';
  import { Button } from './lib/components/ui/button/index.js';
  import Field from './lib/components/ui/Field.svelte';
  import { onChange } from './lib/realtime';
  import { createQuery, setQueryClientContext } from '@tanstack/svelte-query';
  import { queryClient, invalidateForEntities } from './lib/queryClient';

  setQueryClientContext(queryClient);
  import { applyTheme, go, showToast, store, type Screen } from './lib/store.svelte';
  import { Toaster as Sonner } from './lib/components/ui/sonner/index.js';
  import Logo from './lib/components/Logo.svelte';
  import AppShell from './lib/components/AppShell.svelte';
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
    BookOpen, LogIn, Plus, TriangleAlert,
  } from '@lucide/svelte';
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

  // Live counts for the shell's "Today at a glance" pane and badges.
  const summaryQuery = createQuery(() => ({
    queryKey: ['dashboard'],
    queryFn: () => dashboard(),
    enabled: !!store.user,
  }));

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
        // Never let one role's cached queries appear for the next login.
        queryClient.clear();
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
    queryClient.clear();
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
  .login-card {
    padding: 28px;
  }
  /* Wordmark: "Dr" in the current text colour, "Oryx" in the accent.
     On the dark login brand panel the bright brand orange is used
     instead of the palette's text-accent (too dark on navy). */
  .brand-accent {
    color: var(--accent-foreground);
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
              <Button variant="default" disabled={busy} type="submit" class="w-full justify-center">Create administrator</Button>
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
              <Button variant="default" disabled={busy || !loginName.trim()} type="submit" class="w-full justify-center"><LogIn size={15} aria-hidden="true" /> Sign in</Button>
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
        <Button variant="default" disabled={busy} type="submit" class="w-full justify-center">Update credential</Button>
        <Button variant="secondary" type="button" onclick={doLogout} class="w-full justify-center">Sign out</Button>
      </form>
    </div>
  </div>
{:else}
  <AppShell
    user={store.user}
    screen={store.screen}
    summary={summaryQuery.data ?? null}
    online={store.online}
    onNavigate={(screen) => { void loadScreenComponent(screen); go(screen); }}
    onHelp={(slug) => { void loadScreenComponent('help'); go('help', slug ?? store.helpSlug); }}
    onLogout={doLogout}
  >
    {#key store.screen}
      {#if screenError}
        <div class="card text-danger">
          <p>Couldn’t load this screen — the app may have been updated.</p>
          <Button variant="secondary" class="mt-2" onclick={() => window.location.reload()}>Reload app</Button>
        </div>
      {:else if activeScreen?.screen === store.screen}
        {@const ScreenComponent = activeScreen.component}
        <ScreenComponent />
      {:else}
        <p class="muted">Loading…</p>
      {/if}
    {/key}
  </AppShell>
{/if}

<Sonner theme={store.theme} />
