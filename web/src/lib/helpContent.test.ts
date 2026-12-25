import { describe, expect, it } from 'vitest';
import { ARTICLES, findArticle } from './helpContent';

const ALL_SCREENS = [
  'dashboard',
  'patients',
  'queue',
  'consultation',
  'pharmacy',
  'laboratory',
  'billing',
  'accounts',
  'staff',
  'payroll',
  'users',
  'references',
  'network',
  'settings',
];

describe('help content', () => {
  it('has unique slugs', () => {
    const slugs = ARTICLES.map((a) => a.slug);
    expect(new Set(slugs).size).toBe(slugs.length);
  });

  it('every article is complete enough to read', () => {
    for (const a of ARTICLES) {
      expect(a.title, a.slug).toBeTruthy();
      expect(a.summary, a.slug).toBeTruthy();
      expect(a.minutes, a.slug).toBeGreaterThan(0);
      expect(a.intro.length, a.slug).toBeGreaterThan(0);
      expect(a.steps.length, a.slug).toBeGreaterThan(1);
      expect(a.roles.length, a.slug).toBeGreaterThan(0);
    }
  });

  it('related links point at real articles', () => {
    for (const a of ARTICLES) {
      for (const slug of a.related ?? []) {
        expect(findArticle(slug), `${a.slug} -> ${slug}`).toBeTruthy();
      }
    }
  });

  it('manual covers every workspace screen exactly once', () => {
    const manual = ARTICLES.filter((a) => a.category === 'manual');
    const screens = manual.map((a) => a.screen);
    expect(new Set(screens).size).toBe(manual.length);
    expect([...screens].sort()).toEqual([...ALL_SCREENS].sort());
  });

  it('common tasks exist for the everyday flows', () => {
    const tasks = ARTICLES.filter((a) => a.category === 'tasks').map((a) => a.slug);
    for (const slug of [
      'register-patient',
      'book-appointment',
      'add-walk-in',
      'triage-and-start-encounter',
      'do-a-consultation',
      'dispense-a-prescription',
      'order-a-lab-test',
      'take-a-payment',
    ]) {
      expect(tasks, slug).toContain(slug);
    }
  });
});
