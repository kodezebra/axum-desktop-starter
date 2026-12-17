export interface ChangeEvent {
  /** Monotonically increasing server sequence; 0 marks a synthetic resync. */
  seq: number;
  entity: string;
  id: string;
  action: 'created' | 'updated' | 'deleted' | 'resync' | string;
  roomId?: string;
  assignee?: string;
}

/**
 * Connect to the server's SSE change stream. The browser reconnects
 * automatically after drops; treat every event (including `resync`) as a
 * hint to refetch state — never as the state itself.
 * `onStatus` reports connection state for offline UI. Returns unsubscribe.
 */
export function onChange(
  handler: (event: ChangeEvent) => void,
  onStatus?: (connected: boolean) => void,
): () => void {
  const source = new EventSource('/api/events');
  source.onopen = () => onStatus?.(true);
  source.onerror = () => onStatus?.(false);
  source.onmessage = (message) => {
    try {
      handler(JSON.parse(message.data) as ChangeEvent);
    } catch {
      // ignore malformed frames (heartbeats are comments, not messages)
    }
  };
  return () => source.close();
}
