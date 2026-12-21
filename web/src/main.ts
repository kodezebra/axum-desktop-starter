import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';

const target = document.getElementById('app');
if (!target) throw new Error('missing #app element');

mount(App, { target });

// Query devtools in dev only (dynamic import inside the DEV branch:
// prod builds drop it). Mounted as a sibling app so App.svelte stays
// production-clean.
if (import.meta.env.DEV) {
  void import('@tanstack/svelte-query-devtools').then(async ({ SvelteQueryDevtools }) => {
    const { queryClient } = await import('./lib/queryClient');
    const el = document.createElement('div');
    document.body.appendChild(el);
    mount(SvelteQueryDevtools, { target: el, props: { client: queryClient } });
  });
}
