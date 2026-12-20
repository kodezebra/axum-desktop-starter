/**
 * Shared helpers for the pickers (CommandPicker popover + inline combobox,
 * Select, DatePicker).
 */

/**
 * Deterministic prefer-bottom placement: only flip above the anchor when
 * there is too little room below for a usable list. Floating UI's default
 * flip compares against the content's natural (pre-size) height, so fields
 * in the lower half of the screen flipped above even with ample space
 * below. Measuring the anchor on open avoids that bistable first paint.
 */
export function preferredSide(el: HTMLElement | null | undefined, minBelow = 160): 'bottom' | 'top' {
  if (!el || typeof window === 'undefined') return 'bottom';
  const rect = el.getBoundingClientRect();
  return window.innerHeight - rect.bottom >= minBelow ? 'bottom' : 'top';
}

export interface TextSegment {
  text: string;
  match: boolean;
}

/** Split `text` into matched/unmatched segments for query tokens (case-insensitive substring). */
export function highlightSegments(text: string, query: string): TextSegment[] {
  const tokens = query.toLowerCase().split(/\s+/).filter((t) => t.length >= 2);
  if (!tokens.length || !text) return [{ text, match: false }];
  const lower = text.toLowerCase();
  const ranges: [number, number][] = [];
  for (const token of tokens) {
    let from = 0;
    for (;;) {
      const i = lower.indexOf(token, from);
      if (i === -1) break;
      ranges.push([i, i + token.length]);
      from = i + token.length;
    }
  }
  if (!ranges.length) return [{ text, match: false }];
  ranges.sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const r of ranges) {
    const last = merged[merged.length - 1];
    if (last && r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
    else merged.push([...r]);
  }
  const segments: TextSegment[] = [];
  let pos = 0;
  for (const [s, e] of merged) {
    if (s > pos) segments.push({ text: text.slice(pos, s), match: false });
    segments.push({ text: text.slice(s, e), match: true });
    pos = e;
  }
  if (pos < text.length) segments.push({ text: text.slice(pos), match: false });
  return segments;
}

/** Every query token must appear in the option's searchable text (label + detail + keywords). */
export function optionMatches(searchable: string, query: string): boolean {
  const tokens = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!tokens.length) return true;
  const hay = searchable.toLowerCase();
  return tokens.every((t) => hay.includes(t));
}
