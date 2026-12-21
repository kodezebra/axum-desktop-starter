import { describe, expect, it } from 'vitest';
import { buildPhraseMap, expandPhraseToken, SYSTEM_PHRASES } from './phrases';

describe('buildPhraseMap', () => {
  it('includes system phrases and aliases', () => {
    const map = buildPhraseMap([]);
    expect(map.get('uti')).toBe(SYSTEM_PHRASES['uti']);
    expect(map.get('ros-neg')).toBe(SYSTEM_PHRASES['rosneg']);
  });

  it('personal phrases override system phrases case-insensitively', () => {
    const map = buildPhraseMap([{ abbreviation: 'UTI', expansion: 'My custom text.' }]);
    expect(map.get('uti')).toBe('My custom text.');
  });
});

describe('expandPhraseToken', () => {
  const phrases = buildPhraseMap([{ abbreviation: 'myplan', expansion: 'Custom plan.' }]);

  it('expands a token at the cursor and lands the cursor after the expansion', () => {
    const out = expandPhraseToken('Patient reviewed.uti', 20, phrases);
    // The ".uti" trigger (dot included) is replaced by the expansion.
    expect(out?.text).toBe(`Patient reviewed${SYSTEM_PHRASES['uti']}`);
    expect(out?.cursor).toBe(out!.text.length);
  });

  it('preserves text after the cursor', () => {
    const out = expandPhraseToken('.uti pain', 4, phrases);
    expect(out?.text).toBe(`${SYSTEM_PHRASES['uti']} pain`);
    expect(out?.cursor).toBe(SYSTEM_PHRASES['uti'].length);
  });

  it('matches case-insensitively and personal phrases', () => {
    expect(expandPhraseToken('plan: .MYPLAN', 13, phrases)?.text).toBe('plan: Custom plan.');
  });

  it('returns null when there is no expandable token', () => {
    expect(expandPhraseToken('no token here', 13, phrases)).toBeNull();
    expect(expandPhraseToken('unknown .zzunknown', 18, phrases)).toBeNull();
    expect(expandPhraseToken('too short .u', 12, phrases)).toBeNull();
    // Token not at the cursor (cursor in the middle of the word).
    expect(expandPhraseToken('.uti', 2, phrases)).toBeNull();
  });
});
