import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  loadShowPathQueryPreference,
  saveShowPathQueryPreference,
  SHOW_PATH_QUERY_STORAGE_KEY
} from './path-query-preference';

describe('show path query preference', () => {
  let store: Map<string, string>;

  beforeEach(() => {
    store = new Map();
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => store.set(key, value)
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('hides the file or folder name field when nothing has been saved', () => {
    expect(loadShowPathQueryPreference()).toBe(false);
  });

  it.each([true, false])('round-trips a saved value of %s', (show) => {
    saveShowPathQueryPreference(show);

    expect(store.get(SHOW_PATH_QUERY_STORAGE_KEY)).toBe(String(show));
    expect(loadShowPathQueryPreference()).toBe(show);
  });

  it('treats unrecognised stored values as hidden', () => {
    store.set(SHOW_PATH_QUERY_STORAGE_KEY, 'yes');

    expect(loadShowPathQueryPreference()).toBe(false);
  });
});
