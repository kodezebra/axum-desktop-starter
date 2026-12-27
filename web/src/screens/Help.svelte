<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    ArrowLeft, BookOpen, ChevronRight, Clock, Lightbulb, Printer, TriangleAlert,
    WifiOff, KeyRound, X,
  } from '@lucide/svelte';
  import { Button } from '../lib/components/ui/button/index.js';
  import { Input } from '../lib/components/ui/input/index.js';
  let searchRef = $state<HTMLInputElement | null>(null);
  import {
    ARTICLES, CATEGORIES, articleSearchText, findArticle, type HelpArticle,
  } from '../lib/helpContent';
  import { go, goHelp, roleCan, showToast, store, type Screen } from '../lib/store.svelte';
  import { Checkbox } from '../lib/components/ui/checkbox/index.js';

  // Screenshots captured by e2e/help-screenshots.spec.ts (fictional demo
  // data). Glob stays empty until they are captured, so the guide builds
  // and ships fine without them — figures simply do not render.
  const shots = import.meta.glob('../assets/help/*.jpg', {
    eager: true,
    query: '?url',
    import: 'default',
  }) as Record<string, string>;
  const shotSrc = (key: string) => shots[`../assets/help/${key}.jpg`];

  const SCREEN_LABELS: Record<Exclude<Screen, 'help'>, string> = {
    dashboard: 'Overview',
    patients: 'Patients',
    queue: 'Appointments & Queue',
    consultation: 'Consultation',
    pharmacy: 'Pharmacy',
    laboratory: 'Laboratory & Imaging',
    billing: 'Billing & Finance',
    accounts: 'Company Accounts',
    staff: 'Staff',
    payroll: 'Payroll',
    users: 'Users',
    references: 'Reference Library',
    network: 'Network',
    settings: 'Settings',
  };

  let query = $state('');
  let mineOnly = $state(false);
  let tocOpen = $state(false);
  let rootEl = $state<HTMLElement | null>(null);

  const article = $derived(findArticle(store.helpSlug));
  const articleIndex = $derived(article ? ARTICLES.indexOf(article) : -1);
  const prevArticle = $derived(articleIndex > 0 ? ARTICLES[articleIndex - 1] : undefined);
  const nextArticle = $derived(
    articleIndex >= 0 && articleIndex < ARTICLES.length - 1 ? ARTICLES[articleIndex + 1] : undefined,
  );

  // Scroll the guide back to the top whenever the article changes
  // (works in both the in-app layout and the pre-sign-in view).
  $effect(() => {
    void store.helpSlug;
    rootEl?.scrollIntoView({ block: 'start' });
  });

  function forYou(a: HelpArticle): boolean {
    const role = store.user?.role;
    if (!role) return false;
    if (!a.areas) return true;
    return a.areas.some((area) => (area === 'admin' ? role === 'ADMIN' : roleCan(role, area)));
  }

  function visible(a: HelpArticle): boolean {
    if (mineOnly && store.user && !forYou(a)) return false;
    const q = query.trim().toLowerCase();
    return !q || articleSearchText(a).includes(q);
  }

  const byCategory = $derived(
    CATEGORIES.map((c) => ({
      ...c,
      items: ARTICLES.filter((a) => a.category === c.id && visible(a)),
    })),
  );
  const taskArticles = $derived(ARTICLES.filter((a) => a.category === 'tasks' && visible(a)));
  const hasActiveFilter = $derived(!!query.trim() || (mineOnly && !!store.user));

  function openArticle(slug: string) {
    tocOpen = false;
    goHelp(slug);
  }

  const esc = (s: string) =>
    s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  function printGuide(list: HelpArticle[], title: string) {
    const w = window.open('', '_blank');
    if (!w) {
      showToast('Please allow pop-ups to print the guide', 'err');
      return;
    }
    const body = list
      .map(
        (a) => `<section>
          <h2>${esc(a.title)}</h2>
          <p class="meta">${esc(a.summary)} · For: ${esc(a.roles.join(', '))}</p>
          ${a.intro.map((p) => `<p>${esc(p)}</p>`).join('')}
          <ol>${a.steps.map((s) => `<li>${esc(s)}</li>`).join('')}</ol>
          ${(a.tips ?? []).length ? `<h3>Good to know</h3><ul>${(a.tips ?? []).map((t) => `<li>${esc(t)}</li>`).join('')}</ul>` : ''}
          ${a.warning ? `<p class="warning"><strong>Take care:</strong> ${esc(a.warning)}</p>` : ''}
        </section>`,
      )
      .join('');
    w.document.write(
      `<!doctype html><html><head><meta charset="utf-8"><title>${esc(title)}</title>` +
        `<style>body{font-family:system-ui,sans-serif;max-width:760px;margin:32px auto;padding:0 20px;color:#222;line-height:1.55}` +
        `h1{font-size:26px}h2{font-size:20px;margin-top:36px}.meta{color:#666;font-size:13px}` +
        `li{margin:6px 0}.warning{border:1px solid #b42318;border-radius:8px;padding:10px 14px}` +
        `section{page-break-inside:avoid}</style></head><body><h1>${esc(title)}</h1>${body}` +
        `<script>window.onload=function(){window.print()}<\/script></body></html>`,
    );
    w.document.close();
  }
</script>

<div bind:this={rootEl} class="space-y-5">
  {#if store.publicHelp && !store.user}
    <Card class="gap-0 p-4 flex flex-wrap items-center gap-3 border-l-4" style="border-left-color: var(--primary)">
      <BookOpen size={18} aria-hidden="true" />
      <p class="min-w-0 flex-1 text-sm">
        You are reading help before signing in — for example "Signing in" below. Patient information
        only appears after you sign in with your own account.
      </p>
      <Button variant="secondary" onclick={() => go('dashboard')}>Back to sign in</Button>
    </Card>
  {/if}

  <div class="grid items-start gap-5 lg:grid-cols-[280px_minmax(0,1fr)]">
    <aside aria-label="Help topics" class="space-y-4 lg:sticky lg:top-0">
      <Button variant="secondary" type="button" class="w-full justify-between lg:hidden" aria-expanded={tocOpen} onclick={() => (tocOpen = !tocOpen)}>
        <span>Browse help topics</span>
        <ChevronRight size={16} aria-hidden="true" class={tocOpen ? 'rotate-90' : ''} />
      </Button>
      <div class="space-y-4 {tocOpen ? '' : 'hidden'} lg:block">
        <div>
          <Label for="help-search">Search help</Label>
          <div class="relative flex items-center">
            <Input bind:ref={searchRef} id="help-search" type="search" bind:value={query} class="w-full pr-8" placeholder="e.g. payment, queue, printer…" aria-label="Search help" />
            {#if query}
              <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear help search" title="Clear help search" onclick={() => { query = ''; searchRef?.focus(); }}>
                <X size={14} aria-hidden="true" />
              </button>
            {/if}
          </div>
          {#if store.user}
            <label class="mt-2 flex items-center gap-2 text-sm">
              <Checkbox bind:checked={mineOnly} /> Only show guides for my role
            </label>
          {/if}
        </div>
        {#each byCategory as cat (cat.id)}
          {#if cat.items.length > 0}
            <nav aria-label={cat.label}>
              <h3 class="px-2.5 pt-3 pb-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{cat.label}</h3>
              {#each cat.items as a (a.slug)}
                <Button
                  type="button"
                  variant={store.helpSlug === a.slug ? 'secondary' : 'ghost'}
                  class="w-full justify-start gap-2.5 px-3"
                  aria-current={store.helpSlug === a.slug ? 'page' : undefined}
                  onclick={() => openArticle(a.slug)}
                >
                  <span class="min-w-0 flex-1 truncate text-left">{a.title}</span>
                  {#if forYou(a)}<span class="shrink-0 text-[11px] font-semibold text-success">For you</span>{/if}
                </Button>
              {/each}
            </nav>
          {/if}
        {/each}
        {#if byCategory.every((c) => c.items.length === 0)}
          <p class="text-muted-foreground text-sm">No topics match your search. Try a shorter word, like “pay” or “queue”.</p>
        {/if}
      </div>
    </aside>

    <section class="min-w-0">
      {#if article}
        <article class="space-y-5">
          <div>
            <Button variant="ghost" size="sm" onclick={() => openArticle('')}>
              <ArrowLeft size={14} aria-hidden="true" /> All help topics
            </Button>
            <p class="text-muted-foreground mt-3 text-xs font-semibold uppercase tracking-wide">
              {CATEGORIES.find((c) => c.id === article.category)?.label}
            </p>
            <div class="mt-1 flex flex-wrap items-start gap-3">
              <h2 class="min-w-0 flex-1 text-2xl font-bold" tabindex="-1">{article.title}</h2>
              <Button variant="secondary" size="sm" onclick={() => printGuide([article], article.title)}>
                <Printer size={14} aria-hidden="true" /> Print this guide
              </Button>
            </div>
            <p class="text-muted-foreground mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
              <span class="inline-flex items-center gap-1"><Clock size={13} aria-hidden="true" /> {article.minutes} min read</span>
              <span>For: {article.roles.join(', ')}</span>
              {#if forYou(article)}<span class="font-semibold text-success">For you</span>{/if}
            </p>
          </div>

          {#each article.intro as para (para)}
            <p class="leading-relaxed">{para}</p>
          {/each}

          {#if article.screenshot && shotSrc(article.screenshot)}
            <figure>
              <img
                src={shotSrc(article.screenshot)}
                alt={`Screenshot for ${article.title}`}
                loading="lazy"
                class="w-full rounded-xl border border-border"
              />
              <figcaption class="text-muted-foreground mt-1.5 text-xs">
                {article.screenshotCaption ?? `Screenshot: ${article.title}`}
              </figcaption>
            </figure>
          {/if}

          <Card class="gap-0 p-4">
            <h3 class="mb-3 font-semibold">Steps</h3>
            <ol class="space-y-3">
              {#each article.steps as step, i (i)}
                <li class="flex gap-3">
                  <span
                    class="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-bold bg-primary text-primary-foreground"
                    aria-hidden="true">{i + 1}</span
                  >
                  <span class="leading-relaxed">{step}</span>
                </li>
              {/each}
            </ol>
          </Card>

          {#if article.tips?.length}
            <Card class="gap-0 p-4">
              <h3 class="mb-2 flex items-center gap-2 font-semibold">
                <Lightbulb size={16} aria-hidden="true" /> Good to know
              </h3>
              <ul class="list-disc space-y-1.5 pl-5 leading-relaxed">
                {#each article.tips as tip (tip)}<li>{tip}</li>{/each}
              </ul>
            </Card>
          {/if}

          {#if article.warning}
            <Card class="gap-0 p-4 border-l-4" style="border-left-color: var(--destructive)" role="note">
              <h3 class="mb-1 flex items-center gap-2 font-semibold text-destructive">
                <TriangleAlert size={16} aria-hidden="true" /> Take care
              </h3>
              <p class="leading-relaxed">{article.warning}</p>
            </Card>
          {/if}

          {#if article.screen && store.user}
            <div>
              <Button variant="default" onclick={() => go(article.screen!)} class="w-full justify-center sm:w-auto">
                Open {SCREEN_LABELS[article.screen]} <ChevronRight size={15} aria-hidden="true" />
              </Button>
            </div>
          {/if}

          {#if article.related?.length}
            <div>
              <h3 class="mb-2 font-semibold">Related guides</h3>
              <div class="flex flex-wrap gap-2">
                {#each article.related as slug (slug)}
                  {@const rel = findArticle(slug)}
                  {#if rel}
                    <Button variant="secondary" type="button" onclick={() => openArticle(slug)}>{rel.title}</Button>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}

          <div class="flex flex-wrap items-center justify-between gap-2 border-t pt-4 border-border">
            {#if prevArticle}
              <Button variant="ghost" onclick={() => openArticle(prevArticle.slug)}>
                <ArrowLeft size={14} aria-hidden="true" /> {prevArticle.title}
              </Button>
            {:else}<span></span>{/if}
            {#if nextArticle}
              <Button variant="ghost" onclick={() => openArticle(nextArticle.slug)}>
                {nextArticle.title} <ChevronRight size={14} aria-hidden="true" />
              </Button>
            {/if}
          </div>
        </article>
      {:else}
        <div class="space-y-5">
          {#if store.helpSlug}
            <p class="text-destructive" role="status">
              We couldn’t find a topic called “{store.helpSlug}” — showing all help topics instead.
            </p>
          {/if}
          <Card class="gap-0 p-4">
            <div class="flex flex-wrap items-start gap-3">
              <div class="min-w-0 flex-1">
                <h2 class="text-2xl font-bold">Help &amp; user manual</h2>
                <p class="mt-2 leading-relaxed">
                  Plain step-by-step guides for everyday clinic work — registering patients, the queue,
                  consultations, pharmacy, laboratory, billing — plus a short manual page for every
                  screen. Use the search box or browse topics on the left. Guides marked
                  <span class="font-semibold text-success">For you</span> match your role.
                </p>
              </div>
              <Button variant="secondary" onclick={() => printGuide(ARTICLES, 'Dr Oryx — help & user manual')}>
                <Printer size={15} aria-hidden="true" /> Print full manual
              </Button>
            </div>

          </Card>

          <section aria-label="Common tasks">
            <h3 class="mb-2 text-lg font-semibold">{hasActiveFilter ? 'Matching common tasks' : 'Common tasks'}</h3>
            {#if taskArticles.length === 0}
              <p class="text-muted-foreground text-sm">No common-task guides match. Try clearing the search.</p>
            {:else}
              <div class="grid gap-3 sm:grid-cols-2">
                {#each taskArticles as a (a.slug)}
                  <button type="button" class="card text-left transition hover:border-border-strong" onclick={() => openArticle(a.slug)}>
                    <span class="flex items-center gap-2 font-semibold">
                      <span class="min-w-0 flex-1">{a.title}</span>
                      {#if forYou(a)}<span class="shrink-0 text-[11px] font-semibold text-success">For you</span>{/if}
                    </span>
                    <span class="text-muted-foreground mt-1 block text-sm leading-relaxed">{a.summary}</span>
                    <span class="text-muted-foreground mt-2 flex items-center gap-1 text-xs">
                      <Clock size={12} aria-hidden="true" /> {a.minutes} min · For {a.roles[0]}{a.roles.length > 2 ? '…' : ''}
                    </span>
                  </button>
                {/each}
              </div>
            {/if}
          </section>

          {#each byCategory as cat (cat.id)}
            {#if cat.id !== 'tasks' && cat.items.length > 0}
              <section aria-label={cat.label}>
                <h3 class="text-lg font-semibold">{cat.label}</h3>
                <p class="text-muted-foreground mb-2 text-sm">{cat.blurb}</p>
                <div class="flex flex-wrap gap-2">
                  {#each cat.items as a (a.slug)}
                    <Button variant="secondary" type="button" onclick={() => openArticle(a.slug)}>
                      {a.title}
                      {#if forYou(a)}<span class="text-[11px] font-semibold text-success">For you</span>{/if}
                    </Button>
                  {/each}
                </div>
              </section>
            {/if}
          {/each}

          <div class="grid gap-3 sm:grid-cols-2">
            <Card class="gap-0 p-4">
              <h3 class="flex items-center gap-2 font-semibold"><WifiOff size={16} aria-hidden="true" /> Connection dropped?</h3>
              <p class="mt-1.5 text-sm leading-relaxed">
                Keep reading and drafting — changes wait until the green Online pill returns, then save again and confirm.
              </p>
              <Button variant="ghost" size="sm" class="mt-2" onclick={() => openArticle('working-offline')}>
                When the connection drops <ChevronRight size={14} aria-hidden="true" />
              </Button>
            </Card>
            <Card class="gap-0 p-4">
              <h3 class="flex items-center gap-2 font-semibold"><KeyRound size={16} aria-hidden="true" /> Not sure who can do what?</h3>
              <p class="mt-1.5 text-sm leading-relaxed">
                Every login has one role, and the role decides which screens you see. Missing screens are a role question for an administrator.
              </p>
              <Button variant="ghost" size="sm" class="mt-2" onclick={() => openArticle('roles-and-permissions')}>
                Who can do what <ChevronRight size={14} aria-hidden="true" />
              </Button>
            </Card>
          </div>
        </div>
      {/if}
    </section>
  </div>
</div>
