// Shared fetch engine for the clinic REST client.
// Kept module-private (not re-exported from $lib/api).

async function requestOnce<T>(path: string, init?: RequestInit): Promise<T> {
  // Hard timeout so a busy/locked server surfaces an error instead of
  // leaving screens on spinners forever. Caller signals still work.
  const ctrl = new AbortController();
  let timedOut = false;
  const onAbort = () => ctrl.abort();
  init?.signal?.addEventListener('abort', onAbort, { once: true });
  const timer = window.setTimeout(() => {
    timedOut = true;
    ctrl.abort();
  }, 15000);
  let res: Response;
  try {
    res = await fetch(path, {
      credentials: 'same-origin',
      ...init,
      signal: ctrl.signal,
      headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
    });
  } catch (e) {
    if (timedOut) throw new Error('Request timed out after 15s — the server may be busy. Please try again.');
    throw e;
  } finally {
    window.clearTimeout(timer);
    init?.signal?.removeEventListener('abort', onAbort);
  }
  if (!res.ok) {
    if (res.status === 401 && !path.startsWith('/api/v1/auth/')) {
      window.dispatchEvent(new Event('auth-expired'));
    }
    let message = `Request failed (${res.status})`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data.error) message = data.error;
    } catch {
      // keep default message
    }
    throw new Error(message);
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

// In-flight GET dedupe: identical concurrent GETs (refetch storms
// from SSE resyncs + focus + own mutations) share one request
// instead of queueing duplicates behind the server DB lock.
const inflightGets = new Map<string, Promise<unknown>>();
export function request<T>(path: string, init?: RequestInit): Promise<T> {
  const method = (init?.method ?? 'GET').toUpperCase();
  if (method !== 'GET' || init?.body) return requestOnce<T>(path, init);
  const existing = inflightGets.get(path);
  if (existing) return existing as Promise<T>;
  const promise = requestOnce<unknown>(path, init).finally(() => {
    inflightGets.delete(path);
  });
  inflightGets.set(path, promise);
  return promise as Promise<T>;
}

export const enc = encodeURIComponent;
export const V1 = '/api/v1';
