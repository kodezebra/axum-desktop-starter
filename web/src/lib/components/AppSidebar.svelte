<script lang="ts">
  import {
    BookOpen, ChevronDown, LayoutGrid, LogOut, Receipt, Settings as SettingsIcon,
    Stethoscope, Users,
  } from 'lucide-svelte';
  import * as Sidebar from '$lib/components/ui/sidebar/index.js';
  import { useSidebar } from '$lib/components/ui/sidebar/context.svelte.js';
  import * as DropdownMenu from '$lib/components/ui/dropdown-menu/index.js';
  import { Switch } from '$lib/components/ui/switch/index.js';
  import { NAV, NAV_GROUPS, type NavItem } from '$lib/nav';
  import { roleCan, roleLabel, store, type Screen } from '$lib/store.svelte';
  import type { CurrentUser, DashboardSummary } from '$lib/api';

  let {
    user,
    screen,
    summary = null,
    activeGroup = $bindable(''),
    onNavigate,
    onHelp,
    onLogout,
  }: {
    user: CurrentUser;
    screen: Screen;
    summary?: DashboardSummary | null;
    activeGroup: string;
    onNavigate: (screen: Screen) => void;
    onHelp: (slug?: string) => void;
    onLogout: () => void;
  } = $props();

  const sidebar = useSidebar();

  const RAIL = [
    { id: '', label: 'Overview', icon: LayoutGrid, screen: 'dashboard' as Screen },
    { id: 'Front desk', label: 'Front desk', icon: Users },
    { id: 'Clinical', label: 'Clinical', icon: Stethoscope },
    { id: 'Finance', label: 'Finance', icon: Receipt },
    { id: 'Administration', label: 'Administration', icon: SettingsIcon },
    { id: 'help', label: 'Help', icon: BookOpen },
  ];

  let search = $state('');
  let onlyMyRole = $state(true);

  const initials = (name: string) =>
    name.split(/[\s_.-]+/).filter(Boolean).slice(0, 2).map((p) => p[0]?.toUpperCase()).join('') || '?';

  function canSee(item: NavItem): boolean {
    return !item.area || roleCan(user.role, item.area);
  }

  const visibleGroups = $derived(
    NAV_GROUPS.map((label) => ({
      label,
      items: NAV.filter((n) => n.group === label && (onlyMyRole ? canSee(n) : true)),
    })).filter((g) => g.items.length > 0),
  );

  const counts = $derived.by(() => {
    const q = search.trim().toLowerCase();
    const match = (label: string) => !q || label.toLowerCase().includes(q);
    return {
      waiting: summary?.waiting_today ?? 0,
      inConsultation: summary?.in_progress_today ?? 0,
      pendingRx: summary?.pending_prescriptions ?? 0,
      pendingLab: summary?.pending_lab_orders ?? 0,
      unpaid: summary?.unpaid_invoices ?? 0,
      outstanding: summary?.outstanding_ugx ?? 0,
      hasData: !!summary,
      showWaiting: match('waiting queue'),
      showConsultation: match('consultation encounter'),
      showRx: match('pharmacy prescription'),
      showLab: match('laboratory lab order'),
      showBilling: match('billing invoice payment unpaid'),
    };
  });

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

  function pickRail(id: string, target?: Screen) {
    activeGroup = id;
    if (target) {
      if (sidebar.isMobile) sidebar.setOpenMobile(false);
      onNavigate(target);
    } else if (id === 'help') {
      if (sidebar.isMobile) sidebar.setOpenMobile(false);
      onHelp();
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
  const logoutAndClose = () => {
    if (sidebar.isMobile) sidebar.setOpenMobile(false);
    onLogout();
  };

  function formatUgx(value: number): string {
    return `UGX ${value.toLocaleString('en-UG')}`;
  }
</script>

{#snippet railButtons()}
  <Sidebar.Menu>
    {#each RAIL as r (r.label)}
      <Sidebar.MenuItem>
        <Sidebar.MenuButton
          isActive={activeGroup === r.id || (r.id === '' && store.screen === 'dashboard') || (r.id === 'help' && store.screen === 'help')}
          tooltipContent={r.label}
          tooltipContentProps={{ hidden: sidebar.isMobile }}
          aria-label={r.label}
          title={r.label}
          class="!h-11 !w-11 justify-center px-0"
          onclick={() => pickRail(r.id, r.screen)}
        >
          <r.icon size={18} aria-hidden="true" />
        </Sidebar.MenuButton>
      </Sidebar.MenuItem>
    {/each}
  </Sidebar.Menu>
{/snippet}

{#snippet workPane()}
  <div class="flex min-h-0 flex-1 flex-col">
    <Sidebar.Header class="gap-2.5 border-b px-4 py-3 border-sidebar-border">
      <div class="flex items-center justify-between gap-2">
        <p class="truncate text-sm font-semibold">
          {activeGroup === 'help' ? 'Help & manual' : activeGroup || "Today's work"}
        </p>
        <label class="flex shrink-0 items-center gap-1.5 text-xs text-muted">
          <Switch bind:checked={onlyMyRole} aria-label="Show only my workspaces" class="shadow-none" />
          <span>My role</span>
        </label>
      </div>
      <Sidebar.Input bind:value={search} placeholder="Search workspace…" aria-label="Search workspaces" />
    </Sidebar.Header>

    <Sidebar.Content class="gap-3 px-3 py-3">
      {#if counts.hasData && !search.trim()}
        <section aria-label="Today's work" class="card !p-3 !rounded-lg">
          <p class="label mb-2">Today at a glance</p>
          <div class="grid grid-cols-2 gap-2">
            {#if counts.showWaiting}
              <button type="button" class="rounded-lg border border-border bg-surface2/60 p-2 text-left hover:border-border-strong" onclick={() => pickScreen('queue')}>
                <span class="block text-lg font-semibold leading-none tabular-nums">{counts.waiting}</span>
                <span class="muted text-[11px]">Waiting</span>
              </button>
            {/if}
            {#if counts.showConsultation}
              <button type="button" class="rounded-lg border border-border bg-surface2/60 p-2 text-left hover:border-border-strong" onclick={() => pickScreen('consultation')}>
                <span class="block text-lg font-semibold leading-none tabular-nums">{counts.inConsultation}</span>
                <span class="muted text-[11px]">In consultation</span>
              </button>
            {/if}
            {#if counts.showRx}
              <button type="button" class="rounded-lg border border-border bg-surface2/60 p-2 text-left hover:border-border-strong" onclick={() => pickScreen('pharmacy')}>
                <span class="block text-lg font-semibold leading-none tabular-nums">{counts.pendingRx}</span>
                <span class="muted text-[11px]">Pending Rx</span>
              </button>
            {/if}
            {#if counts.showLab}
              <button type="button" class="rounded-lg border border-border bg-surface2/60 p-2 text-left hover:border-border-strong" onclick={() => pickScreen('laboratory')}>
                <span class="block text-lg font-semibold leading-none tabular-nums">{counts.pendingLab}</span>
                <span class="muted text-[11px]">Lab orders</span>
              </button>
            {/if}
            {#if counts.showBilling}
              <button type="button" class="rounded-lg border border-border bg-surface2/60 p-2 text-left hover:border-border-strong" onclick={() => pickScreen('billing')}>
                <span class="block text-lg font-semibold leading-none tabular-nums">{counts.unpaid}</span>
                <span class="muted text-[11px]">Unpaid bills</span>
              </button>
            {/if}
            {#if counts.showBilling}
              <div class="rounded-lg border border-border p-2">
                <span class="block truncate text-xs font-semibold leading-none tabular-nums" title={formatUgx(counts.outstanding)}>{formatUgx(counts.outstanding)}</span>
                <span class="muted text-[11px]">Outstanding</span>
              </div>
            {/if}
          </div>
        </section>
      {/if}

      {#if activeGroup === 'help'}
        <Sidebar.Group>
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
          {@const shown = group.items.filter((i) => !search.trim() || i.label.toLowerCase().includes(search.trim().toLowerCase()) || group.label.toLowerCase().includes(search.trim().toLowerCase()))}
          {#if shown.length > 0}
            <Sidebar.Group class="px-0 py-1">
              <Sidebar.GroupLabel class="px-1.5 text-[11px] uppercase tracking-wide">{group.label}</Sidebar.GroupLabel>
              <Sidebar.Menu>
                {#each shown as item (item.screen)}
                  {@const badge = badgeFor(item)}
                  <Sidebar.MenuItem>
                    <Sidebar.MenuButton
                      isActive={store.screen === item.screen}
                      title={onlyMyRole ? item.blurb : `Requires: ${roleLabel(NAV.find((n) => n.screen === item.screen)?.area ?? '')}`}
                      aria-disabled={!onlyMyRole && !canSee(item) || undefined}
                      class="min-h-10"
                      onclick={() => pickScreen(item.screen)}
                    >
                      <item.icon size={16} aria-hidden="true" />
                      <span class="min-w-0 flex-1 truncate">{item.label}</span>
                      {#if !onlyMyRole && !canSee(item)}
                        <span class="muted text-[10px]" aria-hidden="true">Locked</span>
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
          <p class="muted px-2 text-xs">No workspace matches “{search}”.</p>
        {/if}
      {/if}
    </Sidebar.Content>

    <Sidebar.Footer class="border-t px-3 py-2.5 border-sidebar-border">
      <div class="flex items-center gap-2.5">
        <span class="flex size-8 shrink-0 items-center justify-center rounded-full text-xs font-bold bg-accent text-accent-ink" aria-hidden="true">{initials(user.username)}</span>
        <div class="min-w-0 flex-1">
          <p class="truncate text-xs font-semibold">{user.username}</p>
          <p class="muted truncate text-[11px]">{roleLabel(user.role)}</p>
        </div>
        <button type="button" class="btn px-2 py-1" title="Settings" aria-label="Settings" onclick={() => pickScreen('settings')}>
          <SettingsIcon size={14} aria-hidden="true" />
        </button>
        <button type="button" class="btn px-2 py-1" title="Log out" aria-label="Log out" onclick={logoutAndClose}>
          <LogOut size={14} aria-hidden="true" />
        </button>
      </div>
    </Sidebar.Footer>
  </div>
{/snippet}

{#if sidebar.isMobile}
  <!-- Occasional phone use: single-column drawer with rail + work pane. -->
  <Sidebar.Root collapsible="offcanvas" class="[&>[data-sidebar=sidebar]]:flex-row">
    <div class="flex h-full w-full">
      <div class="flex w-14 shrink-0 flex-col border-e border-sidebar-border bg-sidebar p-1.5">
        <div class="flex size-9 items-center justify-center rounded-lg bg-accent text-accent-ink mb-2" aria-hidden="true">
          <LayoutGrid size={18} />
        </div>
        {@render railButtons()}
      </div>
      {@render workPane()}
    </div>
    <Sidebar.Rail />
  </Sidebar.Root>
{:else}
  <!-- Desktop (>= 768px): 09's nested sidebars — icon rail + persistent work pane. -->
  <Sidebar.Root collapsible="icon" class="overflow-hidden [&>[data-sidebar=sidebar]]:flex-row">
    <Sidebar.Root collapsible="none" class="!w-(--sidebar-width-icon) border-e border-sidebar-border">
      <Sidebar.Header class="items-center justify-center px-1.5">
        <div class="flex size-9 items-center justify-center rounded-lg bg-accent text-accent-ink" title={roleLabel(user.role)} aria-hidden="true">
          <LayoutGrid size={18} />
        </div>
      </Sidebar.Header>
      <Sidebar.Content class="px-1.5">
        {@render railButtons()}
      </Sidebar.Content>
      <Sidebar.Footer class="px-1.5">
        <Sidebar.Menu>
          <Sidebar.MenuItem>
            <DropdownMenu.Root>
              <DropdownMenu.Trigger>
                {#snippet child({ props })}
                  <Sidebar.MenuButton {...props} size="lg" class="justify-center md:h-10 md:p-0" aria-label="Signed-in user menu" tooltipContent={`${user.username} · ${roleLabel(user.role)}`} tooltipContentProps={{ hidden: false }}>
                    <span class="flex size-9 items-center justify-center rounded-lg text-xs font-bold bg-accent text-accent-ink" aria-hidden="true">{initials(user.username)}</span>
                    <ChevronDown size={13} aria-hidden="true" class="hidden" />
                  </Sidebar.MenuButton>
                {/snippet}
              </DropdownMenu.Trigger>
              <DropdownMenu.Content class="min-w-52 rounded-lg" side="right" align="end" sideOffset={4}>
                <DropdownMenu.Label class="px-2 py-1.5 text-xs">
                  <p class="font-semibold">{user.username}</p>
                  <p class="text-muted">{roleLabel(user.role)}</p>
                </DropdownMenu.Label>
                <DropdownMenu.Separator />
                <DropdownMenu.Item onSelect={() => pickScreen('settings')}>
                  <SettingsIcon size={14} aria-hidden="true" /> Settings
                </DropdownMenu.Item>
                <DropdownMenu.Item onSelect={helpAndClose}>
                  <BookOpen size={14} aria-hidden="true" /> Help &amp; manual
                </DropdownMenu.Item>
                <DropdownMenu.Separator />
                <DropdownMenu.Item onSelect={logoutAndClose}>
                  <LogOut size={14} aria-hidden="true" /> Log out
                </DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Root>
          </Sidebar.MenuItem>
        </Sidebar.Menu>
      </Sidebar.Footer>
    </Sidebar.Root>

    <Sidebar.Root collapsible="none" class="hidden flex-1 !w-auto md:flex group-data-[collapsible=icon]:hidden">
      {@render workPane()}
    </Sidebar.Root>
  </Sidebar.Root>
  <Sidebar.Rail />
{/if}
