<script lang="ts">
  import {
    BookOpen, ChevronDown, LayoutGrid, LogOut, Receipt, Settings as SettingsIcon,
    Stethoscope, TriangleAlert, Users, X,
  } from 'lucide-svelte';
  import { createQuery } from '@tanstack/svelte-query';
  import * as Sidebar from '$lib/components/ui/sidebar/index.js';
  import { useSidebar } from '$lib/components/ui/sidebar/context.svelte.js';
  import * as DropdownMenu from '$lib/components/ui/dropdown-menu/index.js';
  import { Switch } from '$lib/components/ui/switch/index.js';
  import { NAV, NAV_GROUPS, type NavItem } from '$lib/nav';
  import { roleCan, roleLabel, store, type Screen } from '$lib/store.svelte';
  import {
    listInvoices, listLabOrders, listPendingPrescriptions, listQueue, ugx,
    type CurrentUser, type DashboardSummary,
  } from '$lib/api';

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
  let onlyUrgent = $state(false);

  // Live worklist data reuses the exact query keys of the workspace
  // screens, so SSE invalidation and refetches stay in sync with no
  // extra backend routes. Queries run only for the active group.
  const queueQuery = createQuery(() => ({
    queryKey: ['queue'],
    queryFn: () => listQueue(),
    enabled: activeGroup === 'Front desk' && roleCan(user.role, 'queue'),
  }));
  const rxQuery = createQuery(() => ({
    queryKey: ['pending-prescriptions'],
    queryFn: () => listPendingPrescriptions(),
    enabled: activeGroup === 'Clinical' && roleCan(user.role, 'pharmacy'),
  }));
  const labQuery = createQuery(() => ({
    queryKey: ['lab-orders'],
    queryFn: () => listLabOrders(''),
    enabled: activeGroup === 'Clinical' && roleCan(user.role, 'laboratory'),
  }));
  const invoiceQuery = createQuery(() => ({
    queryKey: ['invoices', ''],
    queryFn: () => listInvoices(''),
    enabled: activeGroup === 'Finance' && roleCan(user.role, 'billing'),
  }));

  interface WorkRow {
    key: string;
    screen: Screen;
    id: string;
    name: string;
    number: string;
    detail: string;
    status: string;
    allergies: string | null;
    urgent: boolean;
  }

  const hasWorklist = $derived(
    (activeGroup === 'Front desk' && roleCan(user.role, 'queue')) ||
    (activeGroup === 'Clinical' && (roleCan(user.role, 'pharmacy') || roleCan(user.role, 'laboratory'))) ||
    (activeGroup === 'Finance' && roleCan(user.role, 'billing')),
  );

  const workRows = $derived.by((): WorkRow[] => {
    let rows: WorkRow[] = [];
    if (activeGroup === 'Front desk') {
      const statusRank: Record<string, number> = { WAITING: 0, CALLED: 1, TRIAGED: 2, IN_ENCOUNTER: 3 };
      rows = [...(queueQuery.data ?? [])]
        .sort((a, b) => (statusRank[a.status] ?? 9) - (statusRank[b.status] ?? 9) || a.created_at.localeCompare(b.created_at))
        .map((e) => ({
          key: `q:${e.id}`, screen: 'queue' as Screen, id: e.id,
          name: e.patient_name, number: e.patient_number,
          detail: `${e.status.replaceAll('_', ' ')}${e.priority !== 'NORMAL' ? ` · ${e.priority}` : ''}${e.department ? ` · ${e.department}` : ''}`,
          status: e.status, allergies: e.allergies,
          urgent: e.priority === 'URGENT' || e.priority === 'EMERGENCY',
        }));
    } else if (activeGroup === 'Clinical') {
      const rx = (rxQuery.data ?? []).map((p) => ({
        key: `rx:${p.prescription.id}`, screen: 'pharmacy' as Screen, id: p.prescription.id,
        name: p.patient_name, number: p.patient_number,
        detail: `Rx · ${p.prescription.prescription_number} · ${p.items.length} item${p.items.length === 1 ? '' : 's'}`,
        status: p.prescription.status, allergies: p.allergies, urgent: !!p.allergies,
      }));
      const lab = (labQuery.data ?? []).map((o) => ({
        key: `lab:${o.order.id}`, screen: 'laboratory' as Screen, id: o.order.id,
        name: o.patient_name, number: o.patient_number,
        detail: `Lab · ${o.order.order_number} · ${o.result_count}/${o.item_count} results`,
        status: o.order.status, allergies: null, urgent: o.order.priority === 'URGENT',
      }));
      rows = [...rx, ...lab].sort((a, b) => (b.urgent ? 1 : 0) - (a.urgent ? 1 : 0));
    } else if (activeGroup === 'Finance') {
      const today = new Date().toISOString().slice(0, 10);
      rows = (invoiceQuery.data ?? [])
        .filter((i) => i.balance > 0)
        .sort((a, b) => b.created_at.localeCompare(a.created_at))
        .map((i) => ({
          key: `inv:${i.id}`, screen: 'billing' as Screen, id: i.id,
          name: i.patient_name, number: i.patient_number,
          detail: `${ugx(i.balance)} due · ${i.invoice_number}`,
          status: i.status, allergies: null,
          urgent: !!i.due_date && i.due_date < today,
        }));
    }
    const q = search.trim().toLowerCase();
    return rows.filter((r) =>
      (!q || `${r.name} ${r.number} ${r.detail} ${r.status}`.toLowerCase().includes(q)) &&
      (!onlyUrgent || r.urgent || !!r.allergies),
    );
  });

  function openWorkRow(row: WorkRow) {
    if (row.screen === 'queue') store.selectedQueueId = row.id;
    else if (row.screen === 'pharmacy') store.selectedPrescriptionId = row.id;
    else if (row.screen === 'laboratory') store.selectedLabOrderId = row.id;
    else store.billingInvoiceId = row.id;
    pickScreen(row.screen);
  }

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
      <div class="relative flex items-center">
        <Sidebar.Input bind:value={search} class="pr-8" placeholder="Search patients or workspaces…" aria-label="Search patients or workspaces" />
        {#if search}
          <button
            type="button"
            class="absolute right-1 flex h-6 w-6 items-center justify-center rounded-md text-muted hover:bg-surface2 hover:text-ink"
            aria-label="Clear worklist search"
            title="Clear search"
            onclick={() => (search = '')}
          >
            <X size={13} aria-hidden="true" />
          </button>
        {/if}
      </div>
    </Sidebar.Header>

    <Sidebar.Content class="gap-3 px-3 py-3">
      {#if hasWorklist}
        <section aria-label="Live worklist">
          <div class="flex items-center justify-between gap-2 px-1.5">
            <p class="label">Live worklist · {workRows.length}</p>
            <button
              type="button"
              class="rounded-full border px-2 py-0.5 text-[11px] font-semibold"
              class:border-danger={onlyUrgent}
              class:text-danger={onlyUrgent}
              aria-pressed={onlyUrgent}
              onclick={() => (onlyUrgent = !onlyUrgent)}
            >
              Urgent / Allergy
            </button>
          </div>
          {#if workRows.length}
            <div class="mt-1.5 flex flex-col gap-1">
              {#each workRows.slice(0, 40) as row (row.key)}
                <button
                  type="button"
                  class="flex w-full flex-col gap-0.5 rounded-lg border border-border bg-surface px-2.5 py-2 text-left hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
                  aria-label={`${row.name} ${row.number} ${row.detail}`}
                  onclick={() => openWorkRow(row)}
                >
                  <span class="flex items-center gap-1.5">
                    {#if row.allergies}<TriangleAlert size={13} class="shrink-0 text-danger" aria-hidden="true" />{/if}
                    <span class="min-w-0 flex-1 truncate text-sm font-semibold">{row.name}</span>
                    {#if row.urgent}<span class="shrink-0 rounded bg-danger/10 px-1 text-[10px] font-bold text-danger">PRIORITY</span>{/if}
                  </span>
                  <span class="muted truncate font-mono text-[11px]">{row.number}</span>
                  <span class="muted truncate text-xs">{row.detail}</span>
                </button>
              {/each}
            </div>
            {#if workRows.length > 40}
              <p class="muted px-1.5 pt-1 text-[11px]">Showing first 40 — open the full workspace for all.</p>
            {/if}
          {:else}
            <p class="muted px-1.5 pt-1 text-xs">
              {onlyUrgent ? 'No urgent or allergy cases right now.' : 'Nothing waiting in this area right now.'}
            </p>
          {/if}
        </section>
      {/if}

      {#if counts.hasData && !hasWorklist && !search.trim()}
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
                      disabled={!onlyMyRole && !canSee(item) || undefined}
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
