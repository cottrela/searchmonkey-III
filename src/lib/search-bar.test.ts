import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

describe('search bar', () => {
  it('uses the field and Search button without redundant visible instructions', () => {
    const searchBar = readFileSync(
      new URL('./components/SearchBar.svelte', import.meta.url),
      'utf8'
    );

    expect(searchBar).not.toContain('class="query-meta"');
    expect(searchBar).not.toContain('Enter Search');
    expect(searchBar).toContain('aria-label="Search text"');
    expect(searchBar).toContain('placeholder="Search text"');
  });

  it('keeps the optional file or folder name refinement compact', () => {
    const searchBar = readFileSync(
      new URL('./components/SearchBar.svelte', import.meta.url),
      'utf8'
    );

    expect(searchBar).toContain('>+ Name</button>');
    expect(searchBar).toContain('aria-label="File or folder name"');
    expect(searchBar).toContain('{#if showPathQuery}');
  });

  it('shows the file or folder name field according to the saved setting', () => {
    const searchBar = readFileSync(
      new URL('./components/SearchBar.svelte', import.meta.url),
      'utf8'
    );
    const settings = readFileSync(
      new URL('./components/SettingsDialog.svelte', import.meta.url),
      'utf8'
    );
    const page = readFileSync(new URL('../routes/+page.svelte', import.meta.url), 'utf8');

    expect(searchBar).toMatch(/pathQueryVisible = pathQueryVisibleByDefault;/);
    expect(settings).toMatch(/class="show-path-query"[\s\S]*?checked=\{showPathQuery\}/);
    expect(page).toContain('pathQueryVisibleByDefault={showPathQuery}');
    expect(page).toContain('onShowPathQueryChanged={setShowPathQuery}');
  });
});
