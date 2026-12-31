// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

afterEach(() => cleanup());
import Harness from './pickerSearchHarness.svelte';
import { SEARCH_ERROR } from './pickerSearch.svelte';

const settle = () => new Promise((r) => setTimeout(r, 60));

async function type(text: string) {
  const input = screen.getByTestId('q');
  await fireEvent.input(input, { target: { value: text } });
}

function resultTexts(): string[] {
  return [...screen.getByTestId('results').querySelectorAll('li')].map((li) => li.textContent ?? '');
}

describe('createPickerSearch', () => {
  it('fetches and shows results for a search', async () => {
    const fetchFn = vi.fn(async (q: string) => [`hit:${q}`]);
    render(Harness, { props: { fetchFn } });
    await type('mal');
    await vi.waitFor(() => expect(resultTexts()).toEqual(['hit:mal']));
    expect(fetchFn).toHaveBeenCalledWith('mal');
  });

  it('debounces rapid typing into one fetch with the final text', async () => {
    const fetchFn = vi.fn(async (q: string) => [`hit:${q}`]);
    render(Harness, { props: { fetchFn } });
    await type('m');
    await type('ma');
    await type('mal');
    await vi.waitFor(() => expect(resultTexts()).toEqual(['hit:mal']));
    // Initial '' load on mount, then exactly one fetch for the final text.
    expect(fetchFn.mock.calls).toEqual([[''], ['mal']]);
  });

  it('stays inert below minLength, then searches', async () => {
    const fetchFn = vi.fn(async (q: string) => [`hit:${q}`]);
    render(Harness, { props: { fetchFn, minLength: 2 } });
    await type('m');
    await settle();
    expect(fetchFn).not.toHaveBeenCalled();
    expect(resultTexts()).toEqual([]);
    await type('ma');
    await vi.waitFor(() => expect(resultTexts()).toEqual(['hit:ma']));
  });

  it('surfaces the shared error message when the fetch fails', async () => {
    const fetchFn = vi.fn(async (_q: string): Promise<string[]> => {
      throw new Error('down');
    });
    render(Harness, { props: { fetchFn } });
    await type('mal');
    await vi.waitFor(() => expect(screen.getByTestId('error').textContent).toBe(SEARCH_ERROR));
  });
});
