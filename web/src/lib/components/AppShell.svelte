<script lang="ts">
  import {
    Bell, BookOpen, ChevronDown, CircleCheck, LogOut, RotateCcw, Settings as SettingsIcon,
    TriangleAlert, WifiOff, X,
  } from 'lucide-svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import * as Breadcrumb from '$lib/components/ui/breadcrumb/index.js';
  import { Separator } from '$lib/components/ui/separator/index.js';
  import * as Sidebar from '$lib/components/ui/sidebar/index.js';
  import * as DropdownMenu from '$lib/components/ui/dropdown-menu/index.js';
  import AppSidebar from './AppSidebar.svelte';
  import { NAV, TITLES } from '$lib/nav';
  import {
    dismissToast, go, roleCan, roleLabel, type Screen, type ToastMsg,
  } from '$lib/store.svelte';
  import type { CurrentUser, DashboardSummary, Patient } from '$lib/api';
  import type { Snippet } from 'svelte';

  let {
    user,
    screen,
    summary = null,
    online,
    patient = null,
    toasts,
    onNavigate,
    onHelp,
    onLogout,
    onUndo,
    children,
  }: {
    user: CurrentUser;
    screen: Screen;
    summary?: DashboardSummary | null;
    online: boolean;
    patient?: Patient | null;
    toasts: ToastMsg[];
    onNavigate: (screen: Screen) => void;
    onHelp: (slug?: string) => void;
    onLogout: () => void;
    onUndo?: (fn: () => void) => void;
    children: Snippet;
  } = $props();

  // Which rail group is active; follows the current screen automatically.
  let activeGroup = $state('');
  $effect(() => {
    activeGroup = NAV.find((n) => n.screen === screen)?.group ?? (screen === 'help' ? 'help' : '');
  });

  let mainEl = $state<HTMLElement | null>(null);
  let showTop = $state(false);

  const groupLabel = $derived(
    screen === 'help' ? 'Help' : (NAV.find((n) => n.screen === screen)?.group ?? ''),
  );
  const initials = (name: string) =>
    name.split(/[\s_.-]+/).filter(Boolean).slice(0, 2).map((p) => p[0]?.toUpperCase()).join('') || '?';

  const onSelect = (target: Screen) => {
    if (target === 'help') onHelp();
    else onNavigate(target);
  };
</script>

<Sidebar.Provider style="--sidebar-width: 26rem; --sidebar-width-icon: 4.25rem;">
  <AppSidebar
    {user}
    {screen}
    {summary}
    bind:activeGroup
    onNavigate={onSelect}
    onHelp={onHelp}
    onLogout={onLogout}
  />
  <Sidebar.Inset class="min-w-0">
    <a href="#main-content" class="skip-link">Skip to main content</a>
    <header class="flex h-14 shrink-0 items-center gap-2 border-b px-3 lg:px-4 bg-surface border-border">
      <div class="flex items-center gap-2 px-1">
        <Sidebar.Trigger class="-ms-1" aria-label="Toggle navigation" title="Toggle navigation" />
        <Separator orientation="vertical" class="h-5" />
      </div>
      <Breadcrumb.Root class="min-w-0">
        <Breadcrumb.List>
          {#if groupLabel}
            <Breadcrumb.Item class="hidden md:block">
              <Breadcrumb.Link href="##" class="cursor-default">{groupLabel}</Breadcrumb.Link>
            </Breadcrumb.Item>
            <Breadcrumb.Separator class="hidden md:block" />
          {/if}
          <Breadcrumb.Item>
            <Breadcrumb.Page class="truncate">
              <h1 class="text-base font-semibold">{TITLES[screen]}</h1>
            </Breadcrumb.Page>
          </Breadcrumb.Item>
        </Breadcrumb.List>
      </Breadcrumb.Root>
      {#if patient && screen !== 'consultation' && screen !== 'patients' && roleCan(user.role, 'consultation')}
        <button
          class="ml-2 hidden items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 py-1 text-sm lg:flex border-border bg-surface-2"
          title="Open patient in Consultation"
          onclick={() => onNavigate('consultation')}
        >
          <span class="max-w-40 truncate font-medium">{patient.first_name} {patient.last_name}</span>
          <span class="muted shrink-0 text-xs">{patient.patient_number}</span>
          {#if patient.allergies}<span class="flex items-center gap-0.5 font-semibold text-danger"><TriangleAlert size={12} aria-hidden="true" /> Allergy</span>{/if}
        </button>
      {/if}

      <div class="ml-auto flex items-center gap-2">
        <span
          class="hidden items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-semibold sm:flex"
          style="border-color:{online ? 'var(--success)' : 'var(--danger)'};color:{online ? 'var(--success)' : 'var(--danger)'}"
          role="status"
        >
          <span class="h-2 w-2 rounded-full bg-current" aria-hidden="true"></span>
          {online ? 'Online' : 'Offline'}
        </span>
        <button type="button" class="btn px-2 sm:px-3" aria-label="Help and user manual" title="Help &amp; user manual (Ctrl+/)" onclick={() => onHelp()}>
          <BookOpen size={17} aria-hidden="true" /> <span class="hidden sm:inline">Help</span>
        </button>
        <DropdownMenu.Root>
          <DropdownMenu.Trigger>
            {#snippet child({ props })}
              <button type="button" class="btn relative px-2" aria-label="Notifications" title="Notifications" {...props}>
                <Bell size={17} aria-hidden="true" />
                {#if !online || toasts.length > 0}
                  <span class="absolute top-1 right-1 h-2 w-2 rounded-full bg-danger" aria-hidden="true"></span>
                {/if}
              </button>
            {/snippet}
          </DropdownMenu.Trigger>
          <DropdownMenu.Content class="w-80 max-w-[92vw] rounded-lg" align="end">
            <p class="px-2 pt-1 pb-1 text-sm font-semibold">Notifications</p>
            {#if !online}
              <div class="menu-note text-danger"><WifiOff size={15} aria-hidden="true" /> <span>Disconnected from the host. Showing last loaded data; changes will fail until it reconnects.</span></div>
            {:else}
              <div class="menu-note text-success"><CircleCheck size={15} aria-hidden="true" /> <span>Connected to the host.</span></div>
            {/if}
            {#if toasts.length > 0}
              {@const t = toasts[toasts.length - 1]}
              <div class="menu-note" class:text-danger={t.kind === 'err'} class:text-accent-ink-text={t.kind === 'ok'}>
                {#if t.kind === 'err'}<TriangleAlert size={15} aria-hidden="true" />{:else}<CircleCheck size={15} aria-hidden="true" />{/if}
                <span>{t.message}</span>
              </div>
            {:else if online}
              <div class="menu-note muted"><span>No new notifications.</span></div>
            {/if}
            <DropdownMenu.Separator class="menu-separator" />
            <DropdownMenu.Item class="menu-item" onSelect={() => onNavigate('settings')}>
              <SettingsIcon size={15} aria-hidden="true" /> Open settings
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Root>
        <DropdownMenu.Root>
          <DropdownMenu.Trigger>
            {#snippet child({ props })}
              <button type="button" class="btn px-2" aria-label="Account menu for {user.username}" title={user.username} {...props}>
                <span class="flex h-7 w-7 items-center justify-center rounded-full text-xs font-bold bg-accent text-accent-ink" aria-hidden="true">{initials(user.username)}</span>
                <span class="hidden text-sm font-medium md:inline">{user.username}</span>
                <ChevronDown size={14} class="muted" aria-hidden="true" />
              </button>
            {/snippet}
          </DropdownMenu.Trigger>
          <DropdownMenu.Content class="w-56 rounded-lg" align="end">
            <div class="border-b border-border px-3 py-2">
              <p class="truncate text-sm font-semibold">{user.username}</p>
              <p class="muted text-xs">{roleLabel(user.role)}</p>
            </div>
            <DropdownMenu.Item class="menu-item" onSelect={() => onHelp()}>
              <BookOpen size={15} aria-hidden="true" /> Help &amp; manual
            </DropdownMenu.Item>
            <DropdownMenu.Item class="menu-item" onSelect={() => onNavigate('settings')}>
              <SettingsIcon size={15} aria-hidden="true" /> Settings
            </DropdownMenu.Item>
            <DropdownMenu.Item class="menu-item" onSelect={onLogout}>
              <LogOut size={15} aria-hidden="true" /> Log out
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Root>
      </div>
    </header>

    {#if !online}
      <div class="flex items-center gap-2 px-4 py-2 text-sm bg-surface-2 text-danger" role="status">
        <WifiOff size={15} aria-hidden="true" /> Disconnected from the host — showing last loaded data. Changes will fail until it reconnects.
      </div>
    {/if}

    <div class="pointer-events-none fixed right-4 bottom-4 z-[60] w-[min(92vw,380px)] space-y-2" aria-live="polite">
      {#each toasts as t (t.id)}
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
            <Button variant="ghost" size="sm" onclick={() => { onUndo?.(t.undo!); dismissToast(t.id); }}><RotateCcw size={13} aria-hidden="true" /> Undo</Button>
          {/if}
          <Button variant="ghost" size="sm" label="Dismiss notification" onclick={() => dismissToast(t.id)} class="px-1"><X size={14} aria-hidden="true" /></Button>
        </div>
      {/each}
    </div>

    {#if showTop}
      <button
        type="button"
        class="btn fixed bottom-4 left-4 z-50 min-h-11 shadow-lg md:hidden"
        aria-label="Back to top"
        onclick={() => mainEl?.scrollTo({ top: 0, behavior: 'smooth' })}
      >
        ↑ Top
      </button>
    {/if}
    <div
      bind:this={mainEl}
      id="main-content"
      tabindex="-1"
      class="min-h-0 flex-1 overflow-y-auto overflow-x-clip p-4 xl:p-6"
      onscroll={() => (showTop = (mainEl?.scrollTop ?? 0) > 400)}
    >
      <div class="mx-auto w-full max-w-[1600px] @container/main">
        {@render children()}
      </div>
    </div>
  </Sidebar.Inset>
</Sidebar.Provider>
