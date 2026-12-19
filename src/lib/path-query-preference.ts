export const SHOW_PATH_QUERY_STORAGE_KEY = 'searchmonkey:show-path-query';

export function loadShowPathQueryPreference(): boolean {
  return localStorage.getItem(SHOW_PATH_QUERY_STORAGE_KEY) === 'true';
}

export function saveShowPathQueryPreference(show: boolean) {
  localStorage.setItem(SHOW_PATH_QUERY_STORAGE_KEY, String(show));
}
