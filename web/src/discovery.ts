import { invoke } from '@tauri-apps/api/core';
import './app.css';

interface DiscoveredHost {
  hostId: string;
  name: string;
  address: string;
  hostname: string;
  port: number;
  apiVersion: string;
}

const LAST_HOST_KEY = 'lastHost';

const app = document.getElementById('app');
if (!app) throw new Error('missing #app element');

app.innerHTML = `
  <main class="mx-auto max-w-md px-4 py-10 font-sans text-stone-900">
    <h1 class="text-xl font-semibold">Connect to a host</h1>
    <p id="status" class="mt-1 text-sm text-stone-500">Looking for hosts on this network…</p>
    <ul id="hosts" class="mt-4 space-y-2"></ul>
    <form id="manual" class="mt-8 border-t border-stone-200 pt-4">
      <label class="text-sm text-stone-600">
        Or enter an address manually (IP and port)
        <input id="addr" type="text" placeholder="192.168.1.20:8899"
               class="mt-1 block w-full rounded-md border border-stone-300 px-3 py-2 text-sm outline-none focus:border-teal-600" />
      </label>
      <button type="submit"
              class="mt-3 rounded-md bg-teal-700 px-4 py-2 text-sm font-medium text-white hover:bg-teal-800">
        Connect
      </button>
    </form>
  </main>
`;

const statusEl = app.querySelector<HTMLElement>('#status');
const listEl = app.querySelector<HTMLUListElement>('#hosts');

function connect(hostId: string | null, url: string) {
  if (hostId) {
    try {
      localStorage.setItem(LAST_HOST_KEY, JSON.stringify({ hostId, url }));
    } catch {
      // storage unavailable; discovery still works manually
    }
  }
  window.location.href = url;
}

function renderHosts(hosts: DiscoveredHost[]) {
  if (!listEl || !statusEl) return;
  if (hosts.length === 0) {
    statusEl.textContent = 'No hosts found yet. Is a host running with LAN mode on?';
    listEl.innerHTML = '';
    return;
  }
  statusEl.textContent = 'Hosts on this network:';
  listEl.innerHTML = '';
  for (const host of hosts) {
    const li = document.createElement('li');
    const button = document.createElement('button');
    button.className =
      'block w-full rounded-md border border-stone-300 bg-white px-3 py-2 text-left hover:border-teal-600';
    button.innerHTML = `<span class="block text-sm font-medium"></span><span class="block text-xs text-stone-500"></span>`;
    const [title, sub] = button.querySelectorAll('span');
    if (title) title.textContent = host.name;
    if (sub) sub.textContent = `${host.address}:${host.port}`;
    button.addEventListener('click', () =>
      connect(host.hostId, `http://${host.address}:${host.port}`),
    );
    li.appendChild(button);
    listEl.appendChild(li);
  }
}

const connectFailed = new URLSearchParams(window.location.search).get('error') === 'connect';

function maybeAutoConnect(hosts: DiscoveredHost[]): boolean {
  if (connectFailed) return false; // just bounced back from a failed host; let the user choose
  try {
    const raw = localStorage.getItem(LAST_HOST_KEY);
    if (!raw) return false;
    const last = JSON.parse(raw) as { hostId?: string };
    // Always navigate to the host's currently discovered address; a stored
    // URL may point at a stale IP (e.g. 127.0.0.1 from an earlier session).
    const host = last.hostId ? hosts.find((h) => h.hostId === last.hostId) : undefined;
    if (host) {
      window.location.href = `http://${host.address}:${host.port}`;
      return true;
    }
  } catch {
    // ignore malformed storage
  }
  return false;
}

async function refreshHosts(): Promise<boolean> {
  try {
    const hosts = await invoke<DiscoveredHost[]>('list_hosts');
    renderHosts(hosts);
    return maybeAutoConnect(hosts);
  } catch {
    return false; // not running inside the Tauri shell: manual entry only
  }
}

app.querySelector('#manual')?.addEventListener('submit', (event) => {
  event.preventDefault();
  const input = app.querySelector<HTMLInputElement>('#addr');
  let value = (input?.value.trim() ?? '').replace(/^https?:\/\//, '').replace(/\/+$/, '');
  if (!value) return;
  // Append the default port when the user typed a bare IP/host name.
  const hostPart = value.split('/')[0];
  if (!hostPart.includes(':')) value = `${value.split('/')[0]}:8899${value.slice(hostPart.length)}`;
  connect(null, `http://${value}`);
});

if (connectFailed && statusEl) {
  statusEl.textContent = 'Could not connect to that host. It may be offline — pick another or retry.';
}

void refreshHosts().then((inShell) => {
  if (inShell) {
    const timer = setInterval(() => {
      void refreshHosts().then((navigated) => {
        if (navigated) clearInterval(timer);
      });
    }, 2000);
  } else if (statusEl) {
    statusEl.textContent = 'Enter a host address to connect.';
  }
});
