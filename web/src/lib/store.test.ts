// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { roleCan, roleLabel } from './store.svelte';

describe('roleCan', () => {
  it('denies everything without a role', () => {
    expect(roleCan(undefined, 'patients')).toBe(false);
  });

  it('grants admins every workspace', () => {
    for (const area of ['patients', 'queue', 'consultation', 'pharmacy', 'laboratory', 'billing', 'accounts']) {
      expect(roleCan('ADMIN', area)).toBe(true);
    }
  });

  it('matches the fixed workspace matrix', () => {
    expect(roleCan('RECEPTION', 'queue')).toBe(true);
    expect(roleCan('RECEPTION', 'consultation')).toBe(false);
    expect(roleCan('CLINICIAN', 'queue')).toBe(true);
    expect(roleCan('CLINICIAN', 'consultation')).toBe(true);
    expect(roleCan('CLINICIAN', 'pharmacy')).toBe(true);
    expect(roleCan('NURSE', 'queue')).toBe(true);
    expect(roleCan('NURSE', 'billing')).toBe(false);
    expect(roleCan('PHARMACY', 'pharmacy')).toBe(true);
    expect(roleCan('BILLING', 'accounts')).toBe(true);
    expect(roleCan('BILLING', 'queue')).toBe(false);
    expect(roleCan('LABORATORY', 'laboratory')).toBe(true);
    expect(roleCan('NONE', 'patients')).toBe(false);
  });
});

describe('roleLabel', () => {
  it('labels known roles and passes unknown ones through', () => {
    expect(roleLabel('ADMIN')).toBe('Administrator');
    expect(roleLabel('CLINICIAN')).toBe('Clinician');
    expect(roleLabel('SOMETHING')).toBe('SOMETHING');
  });
});
