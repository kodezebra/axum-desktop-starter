<script lang="ts">
  import {
    BookOpen, LayoutGrid, Receipt,
    Settings as SettingsIcon, Stethoscope, TriangleAlert, Users, X,
  } from '@lucide/svelte';
  import * as Sidebar from '$lib/components/ui/sidebar/index.js';
  import { useSidebar } from '$lib/components/ui/sidebar/context.svelte.js';
  import Logo from './Logo.svelte';
  import { Switch } from '$lib/components/ui/switch/index.js';
  import { Input } from '$lib/components/ui/input/index.js';
  let searchRef = $state<HTMLInputElement | null>(null);
  import { NAV, NAV_GROUPS, primaryScreenForRole, type NavItem } from '$lib/nav';
  import { go, roleCan, roleLabel, store, type Screen } from '$lib/store.svelte';
  import type { CurrentUser, DashboardSummary } from '$lib/api';

  let {
    user,
    screen,
    summary = null,
    activeGroup = $bindable(''),
    onNavigate,
    onHelp,
  }: {
    user: CurrentUser;
    screen: Screen;
    summary?: DashboardSummary | null;
    activeGroup: string;
    onNavigate: (screen: Screen) => void;
    onHelp: (slug?: string) => void;
  } = $props();

  const sidebar = useSidebar();

  const RAIL = [
    { id: '', label: 'Overview', icon: LayoutGrid },
    { id: 'Front desk', label: 'Front desk', icon: Users },
    { id: 'Clinical', label: 'Clinical', icon: Stethoscope },
    { id: 'Finance', label: 'Finance', icon: Receipt },
    { id: 'Administration', label: 'Administration', icon: SettingsIcon },
    { id: 'help', label: 'Help', icon: BookOpen },
  ];

  let search = $state('');
  let onlyMyRole = $state(true);

  function canSee(item: NavItem): boolean {
    return !item.area || roleCan(user.role, item.area);
  }

  const visibleGroups = $derived(
    (activeGroup === '' ? [''] : NAV_GROUPS.filter((g) => activeGroup === g))
      .map((label) => ({
        label,
        items: NAV.filter((n) => n.group === label && (onlyMyRole ? canSee(n) : true)),
      }))
      .filter((g) => g.items.length > 0),
  );

  // Rail entries for groups with nothing this role can open stay hidden
  // (e.g. Clinical for Reception) instead of leading to an empty pane.
  // Turning off "My role" previews other roles' groups (locked), so they return.
  const visibleRail = $derived(
    RAIL.filter((r) => r.id === '' || r.id === 'help' || NAV.some((n) => n.group === r.id && (onlyMyRole ? canSee(n) : true))),
  );

  // Roles whose main workspace sits in the Clinical group get a direct
  // one-click rail button (lab flask, pharmacy pill, consultation scope)
  // instead of a generic "Clinical" group button that opens another menu.
  const primaryItem = $derived.by(() => {
    if (!onlyMyRole) return undefined;
    const primary = primaryScreenForRole(user.role);
    if (!primary || primary === 'dashboard') return undefined;
    const item = NAV.find((n) => n.screen === primary);
    return item?.group === 'Clinical' ? item : undefined;
  });

  interface RailEntry {
    id: string;
    label: string;
    icon: typeof LayoutGrid;
    screen?: Screen;
    badge?: number | null;
  }

  const railEntries = $derived<RailEntry[]>(
    visibleRail.map((r) =>
      primaryItem && r.id === primaryItem.group
        ? {
            id: `primary:${primaryItem.screen}`,
            label: primaryItem.label,
            icon: primaryItem.icon,
            screen: primaryItem.screen,
            badge: badgeFor(primaryItem),
          }
        : r,
    ),
  );

  function badgeFor(item: NavItem): number | null {
    if (!summary) return null;
    switch (item.screen) {
      case 'queue': return summary.waiting_today;
      case 'consultation': return summary.in_progress_today;
      case 'pharmacy': return summary.pending_prescriptions;
      case 'laboratory': return summary.pending_lab_orders;
      case 'billing': return summary.unpaid_invoices;
      default: return null;
    }
  }

  function pickRail(entry: RailEntry) {
    if (entry.screen) {
      if (sidebar.isMobile) sidebar.setOpenMobile(false);
      onNavigate(entry.screen);
      return;
    }
    activeGroup = entry.id;
    if (entry.id === 'help') {
      if (sidebar.isMobile) sidebar.setOpenMobile(false);
      onHelp();
    } else if (entry.id === '') {
      if (sidebar.isMobile) sidebar.setOpenMobile(false);
      onNavigate('dashboard');
    } else {
      sidebar.setOpen(true);
    }
  }

  function pickScreen(item: Screen) {
    if (sidebar.isMobile) sidebar.setOpenMobile(false);
    onNavigate(item);
  }

  const helpAndClose = () => {
    if (sidebar.isMobile) sidebar.setOpenMobile(false);
    onHelp();
  };
</script>

{#snippet railButtons()}
  <Sidebar.Menu>
    {#each railEntries as entry (entry.id)}
      <Sidebar.MenuItem>
        <Sidebar.MenuButton
          isActive={entry.screen
            ? store.screen === entry.screen
            : activeGroup === entry.id || (entry.id === '' && store.screen === 'dashboard') || (entry.id === 'help' && store.screen === 'help')}
          tooltipContent={entry.label}
          tooltipContentProps={{ hidden: sidebar.isMobile }}
          aria-label={entry.label}
          title={entry.label}
          class="!h-10 !w-10 justify-center px-0"
          onclick={() => pickRail(entry)}
        >
          <span class="relative flex items-center justify-center">
            <entry.icon size={21} aria-hidden="true" />
            {#if entry.badge && entry.badge > 0}
              <span class="absolute -top-1.5 -right-2 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[10px] font-semibold text-primary-foreground" aria-hidden="true">{entry.badge > 99 ? '99+' : entry.badge}</span>
            {/if}
          </span>
        </Sidebar.MenuButton>
      </Sidebar.MenuItem>
    {/each}
  </Sidebar.Menu>
{/snippet}

{#snippet menuPane()}
  <div class="flex min-h-0 flex-1 flex-col">
    <Sidebar.Header class="gap-2 border-b px-3 py-2.5 border-sidebar-border">
      <div class="flex items-center justify-between gap-2">
        <p class="truncate text-sm font-semibold">
          {activeGroup === 'help'
            ? 'Help & manual'
            : onlyMyRole && primaryItem && activeGroup === primaryItem.group
              ? 'My workspaces'
              : activeGroup || 'Overview'}
        </p>
        <label class="flex shrink-0 items-center gap-1.5 text-[11px] text-muted-foreground" title={`Show only ${roleLabel(user.role)} workspaces — turn off to preview other roles`}>
          <Switch bind:checked={onlyMyRole} aria-label={`Show only ${roleLabel(user.role)} workspaces`} class="shadow-none" />
          <span class="max-w-24 truncate">{roleLabel(user.role)}</span>
        </label>
      </div>
      <div class="relative flex items-center">
        <Input bind:ref={searchRef} bind:value={search} class="h-8 pr-8 text-xs" placeholder="Search workspaces…" aria-label="Search workspaces" />
        {#if search}
          <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear workspace search" title="Clear workspace search" onclick={() => { search = ''; searchRef?.focus(); }}>
            <X size={14} aria-hidden="true" />
          </button>
        {/if}
      </div>
    </Sidebar.Header>

    <Sidebar.Content class="gap-2 px-2 py-2">
      {#if store.patient}
        {@const nextAction = roleCan(user.role, 'consultation')
          ? { label: 'Open in Consultation →', screen: 'consultation' as Screen, title: 'Open patient in Consultation' }
          : roleCan(user.role, 'queue')
            ? { label: 'Add to queue →', screen: 'queue' as Screen, title: 'Add this patient to the queue' }
            : null}
        <button
          type="button"
          class="w-full rounded-lg border p-2.5 text-left hover:border-border-strong"
          class:border-danger={!!store.patient.allergies}
          class:border-border={!store.patient.allergies}
          title={nextAction?.title ?? 'Selected patient'}
          onclick={() => {
            if (!nextAction) return;
            if (nextAction.screen === 'queue') store.walkinOpen = true;
            pickScreen(nextAction.screen);
          }}
        >
          <span class="flex items-center gap-1.5">
            <span class="min-w-0 flex-1 truncate text-sm font-semibold">{store.patient.first_name} {store.patient.last_name}</span>
            {#if store.patient.allergies}<TriangleAlert size={13} class="shrink-0 text-destructive" aria-hidden="true" />{/if}
          </span>
          <span class="text-muted-foreground block truncate font-mono text-[11px]">{store.patient.patient_number}</span>
          {#if store.patient.allergies}<span class="mt-0.5 block text-[11px] font-semibold leading-snug text-destructive">Allergy: {store.patient.allergies}</span>{/if}
          {#if nextAction}<span class="mt-1 block text-[11px] font-semibold text-accent-foreground">{nextAction.label}</span>{/if}
        </button>
      {/if}

      {#if activeGroup === 'help'}
        <Sidebar.Group class="px-0 py-1">
          <Sidebar.GroupLabel>Help &amp; manual</Sidebar.GroupLabel>
          <Sidebar.Menu>
            <Sidebar.MenuItem>
              <Sidebar.MenuButton isActive={store.screen === 'help'} onclick={helpAndClose}>
                <BookOpen size={16} aria-hidden="true" />
                <span>Open help &amp; manual</span>
              </Sidebar.MenuButton>
            </Sidebar.MenuItem>
          </Sidebar.Menu>
        </Sidebar.Group>
      {:else}
        {#each visibleGroups as group (group.label)}
          {@const shown = group.items.filter((i) => !search.trim() || i.label.toLowerCase().includes(search.trim().toLowerCase()))}
          {#if shown.length > 0}
            <Sidebar.Group class="px-0 py-1">
              {#if group.label}<Sidebar.GroupLabel class="px-1.5 text-[11px] uppercase tracking-wide">{group.label}</Sidebar.GroupLabel>{/if}
              <Sidebar.Menu>
                {#each shown as item (item.screen)}
                  {@const badge = badgeFor(item)}
                  {@const locked = !onlyMyRole && !canSee(item)}
                  <Sidebar.MenuItem>
                    <Sidebar.MenuButton
                      isActive={store.screen === item.screen}
                      title={locked ? `Requires: ${roleLabel(NAV.find((n) => n.screen === item.screen)?.area ?? '')}` : item.blurb}
                      aria-disabled={locked || undefined}
                      disabled={locked || undefined}
                      class="min-h-8"
                      onclick={() => pickScreen(item.screen)}
                    >
                      <item.icon size={16} aria-hidden="true" />
                      <span class="min-w-0 flex-1 truncate">{item.label}</span>
                      {#if locked}
                        <span class="text-muted-foreground text-[10px]" aria-hidden="true">Locked</span>
                      {:else if badge != null && badge > 0}
                        <Sidebar.MenuBadge aria-hidden="true">{badge}</Sidebar.MenuBadge>
                      {/if}
                    </Sidebar.MenuButton>
                  </Sidebar.MenuItem>
                {/each}
              </Sidebar.Menu>
            </Sidebar.Group>
          {/if}
        {/each}
        {#if search.trim() && visibleGroups.every((g) => g.items.every((i) => !i.label.toLowerCase().includes(search.trim().toLowerCase())))}
          <p class="text-muted-foreground px-1.5 text-xs">No workspace matches “{search}”.</p>
        {/if}
      {/if}
    </Sidebar.Content>

  </div>
{/snippet}

{#if sidebar.isMobile}
  <Sidebar.Root collapsible="offcanvas" class="[&>[data-sidebar=sidebar]]:flex-row">
    <div class="flex h-full w-full">
      <div class="flex w-14 shrink-0 flex-col border-e border-sidebar-border bg-sidebar p-1.5">
        <div class="mb-2 flex size-9 items-center justify-center" title="Dr Oryx">
          <Logo size={32} />
        </div>
        {@render railButtons()}
      </div>
      {@render menuPane()}
    </div>
    <Sidebar.Rail />
  </Sidebar.Root>
{:else}
  <Sidebar.Root collapsible="icon" class="overflow-hidden [&>[data-sidebar=sidebar]]:flex-row">
    <Sidebar.Root collapsible="none" class="!w-(--sidebar-width-icon) border-e border-sidebar-border">
      <Sidebar.Header class="items-center justify-center px-1.5">
        <div class="flex size-9 items-center justify-center" title="Dr Oryx">
          <Logo size={32} />
        </div>
      </Sidebar.Header>
      <Sidebar.Content class="px-1.5">
        {@render railButtons()}
      </Sidebar.Content>
    </Sidebar.Root>

    <Sidebar.Root collapsible="none" class="hidden flex-1 !w-auto md:flex group-data-[collapsible=icon]:hidden">
      {@render menuPane()}
    </Sidebar.Root>
  </Sidebar.Root>
  <Sidebar.Rail />
{/if}
