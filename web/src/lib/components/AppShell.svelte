<script lang="ts">
  import {
    BookOpen, ChevronDown, LogOut, Settings as SettingsIcon, WifiOff,
  } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button/index.js';
  import * as Breadcrumb from '$lib/components/ui/breadcrumb/index.js';
  import { Separator } from '$lib/components/ui/separator/index.js';
  import * as Sidebar from '$lib/components/ui/sidebar/index.js';
  import * as DropdownMenu from '$lib/components/ui/dropdown-menu/index.js';
  import AppSidebar from './AppSidebar.svelte';
  import { NAV, TITLES } from '$lib/nav';
  import { go, roleLabel, type Screen } from '$lib/store.svelte';
  import type { CurrentUser, DashboardSummary } from '$lib/api';
  import type { Snippet } from 'svelte';

  let {
    user,
    screen,
    summary = null,
    online,
    onNavigate,
    onHelp,
    onLogout,
    children,
  }: {
    user: CurrentUser;
    screen: Screen;
    summary?: DashboardSummary | null;
    online: boolean;
    onNavigate: (screen: Screen) => void;
    onHelp: (slug?: string) => void;
    onLogout: () => void;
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

<Sidebar.Provider style="--sidebar-width: 18rem; --sidebar-width-icon: 4.25rem;">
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
      <div class="ml-auto flex items-center gap-2">
        <span
          class="hidden items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-semibold sm:flex"
          style="border-color:{online ? 'var(--success)' : 'var(--destructive)'};color:{online ? 'var(--success)' : 'var(--destructive)'}"
          role="status"
        >
          <span class="h-2 w-2 rounded-full bg-current" aria-hidden="true"></span>
          {online ? 'Online' : 'Offline'}
        </span>
        <Button variant="secondary" type="button" class="px-2 sm:px-3" aria-label="Help and user manual" title="Help &amp; user manual (Ctrl+/)" onclick={() => onHelp()}>
          <BookOpen size={17} aria-hidden="true" /> <span class="hidden sm:inline">Help</span>
        </Button>
        <DropdownMenu.Root>
          <DropdownMenu.Trigger>
            {#snippet child({ props })}
              <Button variant="secondary" type="button" class="px-2" aria-label="Account menu for {user.username}" title={user.username} {...props}>
                <span class="flex h-7 w-7 items-center justify-center rounded-full text-xs font-bold bg-primary text-accent-ink" aria-hidden="true">{initials(user.username)}</span>
                <span class="hidden text-sm font-medium md:inline">{user.username}</span>
                <ChevronDown size={14} class="muted" aria-hidden="true" />
              </Button>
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

    {#if showTop}
      <Button variant="secondary" type="button" class="fixed bottom-4 left-4 z-50 min-h-11 shadow-lg md:hidden" aria-label="Back to top" onclick={() => mainEl?.scrollTo({ top: 0, behavior: 'smooth' })}>
        ↑ Top
      </Button>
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
