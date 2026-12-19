<script lang="ts">
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { setTheme } from '@tauri-apps/api/app';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { applyTheme, loadThemePreference, THEME_STORAGE_KEY, type ThemePreference } from '$lib/theme';
  import {
    loadShowPathQueryPreference,
    saveShowPathQueryPreference,
    SHOW_PATH_QUERY_STORAGE_KEY
  } from '$lib/path-query-preference';
  import { getVersion } from '@tauri-apps/api/app';
  import { listen } from '@tauri-apps/api/event';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import PathInput from '$lib/components/PathInput.svelte';
  import PluginsDialog from '$lib/components/PluginsDialog.svelte';
  import AboutDialog from '$lib/components/AboutDialog.svelte';
  import SettingsDialog from '$lib/components/SettingsDialog.svelte';
  import PreviewPanel from '$lib/components/PreviewPanel.svelte';
  import RegexCheatSheetDialog from '$lib/components/RegexCheatSheetDialog.svelte';
  import RegexTester from '$lib/components/RegexTester.svelte';
  import ResultsPanel from '$lib/components/ResultsPanel.svelte';
  import ScopePanel from '$lib/components/ScopePanel.svelte';
  import SearchBar from '$lib/components/SearchBar.svelte';
  import StatusBar from '$lib/components/StatusBar.svelte';
  import TelemetryConsentDialog from '$lib/components/TelemetryConsentDialog.svelte';
  import {
    cancelSearch as cancelSearchCommand,
    disconnectPurchaseConnection,
    getResults,
    getPluginIndexSummary,
    ignorePluginIssue,
    ignorePluginIssueType,
    installPluginPackage,
    installPurchasedPlugin,
    pluginFolderPath,
    queuePluginScan,
    rebuildPluginIndex,
    refreshPurchaseEntitlements,
    refreshPluginSupportedFiles,
    getSearchStatus,
    homeDir,
    listenSearchBufferUpdated,
    listenSearchStatusChanged,
    openFilePath,
    pollPurchaseConnection,
    readFilePreview,
    revealFilePath,
    resetPluginCache,
    retryPluginIssueType,
    setActivePluginVersion,
    setPluginEnabled,
    setPluginIndexPaused,
    setPluginIssueTypeAutoIgnore,
    startPurchaseEmailVerification,
    startSearch as startSearchCommand,
    takeCliLaunch,
    uninstallPluginVersion,
    unignorePluginIssue
  } from '$lib/search';
  import { normalizeExcludePatterns, normalizeIncludePatterns } from '$lib/patterns';
  import { filename, normalizeGlobPattern, parentPath } from '$lib/paths';
  import { loadNetworkSettings, saveNetworkSettings, type NetworkSettings } from '$lib/network-settings';
  import { loadTelemetryState, syncTelemetryConsent, type TelemetryState } from '$lib/telemetry';
  import {
    defaultFileOpenersConfig,
    loadFileOpenersConfig,
    openerForPath,
    parseCommandTemplate,
    saveFileOpenersConfig,
    type FileOpenersConfig
  } from '$lib/file-openers';
  import { shouldAllowNativeContextMenu } from '$lib/ui-policy';
  import { getAvailableUpdate, type AvailableUpdate } from '$lib/update-check';
  import { defaultSearchOptions } from '$lib/types';
  import type {
    FileResultGroup,
    FilePreview,
    CliLaunchRequest,
    PreviewState,
    PluginIndexSummary,
    SearchBufferUpdatedEvent,
    SearchCriteria,
    SearchMatch,
    SearchOptions,
    SearchStatusChangedEvent,
    SearchState
  } from '$lib/types';

  let query = $state('');
  let pathQuery = $state('');
  let path = $state('');
  let includePatterns = $state<string[]>([]);
  let excludePatterns = $state<string[]>([]);
  let contextLines = $state(0);
  let options = $state<SearchOptions>(defaultSearchOptions());
  let resultEncoding = $state<SearchOptions['encoding']>(defaultSearchOptions().encoding);
  let recentSearches = $state<SearchCriteria[]>([]);
  let savedSearches = $state<SearchCriteria[]>([]);

  let matches: SearchMatch[] = [];
  let matchesVersion = $state(0);
  let selected = $state<SearchMatch | null>(null);
  let searchState = $state<SearchState>('idle');
  let errorMessage = $state('');
  let hasSearched = $state(false);
  let nameOnly = $state(false);
  let activeSearchId = $state<number | null>(null);
  let searchUnlisteners: Array<() => void> = [];
  let improveMenuEventUnlisten: (() => void) | null = null;
  let fileOpenersMenuEventUnlisten: (() => void) | null = null;
  let aboutMenuEventUnlisten: (() => void) | null = null;
  let regexCheatSheetMenuEventUnlisten: (() => void) | null = null;
  let releaseNotesMenuEventUnlisten: (() => void) | null = null;
  let websiteMenuEventUnlisten: (() => void) | null = null;
  let reportIssueMenuEventUnlisten: (() => void) | null = null;
  let checkForUpdatesMenuEventUnlisten: (() => void) | null = null;
  let managePluginsMenuEventUnlisten: (() => void) | null = null;
  let installPluginMenuEventUnlisten: (() => void) | null = null;
  let togglePluginIndexingMenuEventUnlisten: (() => void) | null = null;
  let rebuildPluginIndexMenuEventUnlisten: (() => void) | null = null;
  let openPluginFolderMenuEventUnlisten: (() => void) | null = null;
  let appAuthUpdatedEventUnlisten: (() => void) | null = null;
  let cliLaunchEventUnlisten: (() => void) | null = null;
  let cliLaunchErrorEventUnlisten: (() => void) | null = null;
  let previewData = $state<FilePreview | null>(null);
  let previewError = $state('');
  let loadedPreviewKey = '';
  let previewLoadId = 0;
  let previewIsLoading = false;
  let previewViewport = $state<{ path: string; start: number; end: number } | null>(null);
  let workspaceElement = $state<HTMLElement>();
  let previewWidth = $state(360);
  let isResizingPreview = $state(false);
  let filtersOpen = $state(false);
  let regexTesterOpen = $state(false);
  let saveDialogOpen = $state(false);
  let saveSearchName = $state('');
  let saveIncludeFilters = $state(true);
  let saveIncludePath = $state(true);
  let saveIncludeOptions = $state(true);
  let defaultHomePath = '';
  let aboutDialogOpen = $state(false);
  let regexCheatSheetOpen = $state(false);
  let networkSettings = $state<NetworkSettings | null>(null);
  let networkSettingsError = $state('');
  let savingNetworkSettings = $state(false);
  let telemetryState = $state<TelemetryState | null>(null);
  let telemetryDialogOpen = $state(false);
  let telemetryFirstRun = $state(false);
  let fileOpenersDialogOpen = $state(false);
  let fileOpenersConfig = $state<FileOpenersConfig>(defaultFileOpenersConfig());
  let availableUpdate = $state<AvailableUpdate | null>(null);
  let compactView = $state<'results' | 'preview'>('results');
  let layoutMode = $state<'focus' | 'split' | 'full'>('split');
  let oneUpConstrained = $state(false);
  let fullModeAvailable = $state(false);
  let elapsedMs = $state(0);
  let resultFlushTimer: ReturnType<typeof setTimeout> | null = null;
  let searchStatusPollTimer: ReturnType<typeof setInterval> | null = null;
  let pendingMatchesRender = false;
  let searchStartedAt = 0;
  let elapsedTimer: ReturnType<typeof setInterval> | null = null;
  let backendMatchCount = $state(0);
  let resultPullPromise: Promise<void> | null = null;
  let pendingResultPull = false;
  let statusPollInFlight = false;
  let finishingSearchId: number | null = null;
  let resizeFrame = 0;
  let pendingPreviewWidth = 0;
  let scopePanelVisible = true;
  let pluginDialogOpen = $state(false);
  let pluginDialogSelection = $state<string | null>(null);
  let pluginDialogPage = $state<'installed' | 'available' | 'updates' | 'install'>('installed');
  let pluginStatus = $state<PluginIndexSummary | null>(null);
  let pluginStatusError = $state('');
  let pluginStatusPollTimer: ReturnType<typeof setTimeout> | null = null;
  let pluginStatusPollInFlight = false;
  let purchasePollTimer: ReturnType<typeof setTimeout> | null = null;
  let purchasePollInFlight = false;
  let reindexingPaths = $state<Set<string>>(new Set());
  let appVisible = $state(true);
  let marketplaceInstallInFlight = $state(false);
  let cliSearchQueued = false;
  const reindexFeedbackTimers = new Map<string, ReturnType<typeof setTimeout>>();

  const PREVIEW_CONTEXT_LINES = 50;
  const PREVIEW_EDGE_MARGIN = 10;
  const PREVIEW_LOAD_TIMEOUT_MS = 4000;
  const SEARCH_RESULT_FLUSH_MS = 500;
  const SEARCH_RESULT_FLUSH_WHILE_PREVIEW_LOADING_MS = 750;
  const SEARCH_STATUS_POLL_MS = 150;
  const PLUGIN_STATUS_IDLE_POLL_MS = 5000;
  const PLUGIN_STATUS_ACTIVE_POLL_MS = 1000;
  const PLUGIN_STATUS_HEAVY_POLL_MS = 500;
  const REINDEX_FEEDBACK_MS = 3000;
  const MAX_DISPLAYED_MATCHES = 100000;
  const RECENT_SEARCHES_KEY = 'searchmonkey:recent-searches';
  const SAVED_SEARCHES_KEY = 'searchmonkey:saved-searches';
  const DISMISSED_UPDATE_KEY = 'searchmonkey:dismissed-update';
  const UPDATE_DISMISS_MS = 3 * 24 * 60 * 60 * 1000;
  const RELEASE_NOTES_URL = 'https://github.com/cottrela/searchmonkey-v3/releases';
  const WEBSITE_URL = 'https://searchmonkey.dev';
  const REPORT_ISSUE_URL = 'https://github.com/cottrela/searchmonkey-v3/issues';
  const FILE_TYPE_PATTERNS: Record<string, string[]> = {
    text: ['*.txt', '*.md', '*.markdown', '*.rst', '*.csv', '*.tsv', '*.json', '*.yaml', '*.yml', '*.toml', '*.xml'],
    code: [
      '*.c',
      '*.cc',
      '*.cpp',
      '*.cs',
      '*.css',
      '*.go',
      '*.java',
      '*.js',
      '*.jsx',
      '*.kt',
      '*.php',
      '*.py',
      '*.rb',
      '*.rs',
      '*.svelte',
      '*.swift',
      '*.ts',
      '*.tsx',
      '*.vue'
    ],
    logs: ['*.log', '*.out', '*.err', '*.trace']
  };

  const displayedMatchCount = $derived.by(() => {
    matchesVersion;
    return matches.length;
  });
  const groups = $derived.by(() => {
    matchesVersion;
    return sortGroups(groupMatches(matches), options.sort_by, options.sort_direction);
  });
  const displayedMatches = $derived.by(() => {
    matchesVersion;
    return groups.flatMap((group) => group.matches);
  });
  const selectedIndex = $derived.by(() => {
    matchesVersion;
    if (!selected) return -1;
    const current = selected;
    return displayedMatches.findIndex((match) => sameMatch(match, current));
  });
  const selectedFileMatchIndex = $derived.by(() => {
    matchesVersion;
    if (!selected) return -1;
    const current = selected;
    const group = groups.find((resultGroup) => resultGroup.path === current.path);
    return group?.matches.findIndex((match) => sameMatch(match, current)) ?? -1;
  });
  const selectedFileMatchCount = $derived.by(() => {
    matchesVersion;
    if (!selected) return 0;
    const current = selected;
    return groups.find((resultGroup) => resultGroup.path === current.path)?.matches.length ?? 0;
  });
  const preview = $derived.by(() => {
    if (!selected) {
      return {
        filePath: '',
        thumbnailPath: '',
        filePreview: null,
        matches: [],
        activeMatchIndex: -1,
        activeMatch: null
      } satisfies PreviewState;
    }

    return previewFor(selected.path, previewData);
  });
  const regexSamples = $derived.by(() => {
    matchesVersion;
    return matches.slice(0, 300);
  });
  const activeLayoutMode = $derived(oneUpConstrained ? 'focus' : layoutMode === 'full' && !fullModeAvailable ? 'split' : layoutMode);
  const availableLayoutModes = $derived.by(() => {
    if (oneUpConstrained) return ['focus'] as const;
    if (fullModeAvailable) return ['focus', 'split', 'full'] as const;
    return ['focus', 'split'] as const;
  });

  $effect(() => {
    matchesVersion;
    if (reindexingPaths.size === 0) return;

    const outdatedPaths = new Set(matches.filter((match) => match.meta_outdated).map((match) => match.path));
    const completedPaths = [...reindexingPaths].filter((filePath) => !outdatedPaths.has(filePath));
    if (completedPaths.length === 0) return;

    const nextPaths = new Set(reindexingPaths);
    for (const filePath of completedPaths) {
      const timer = reindexFeedbackTimers.get(filePath);
      if (timer) {
        clearTimeout(timer);
        reindexFeedbackTimers.delete(filePath);
      }
      nextPaths.delete(filePath);
    }
    reindexingPaths = nextPaths;
  });
  const scopePanelVisibleInLayout = $derived(activeLayoutMode === 'full');
  const sidePanelVisibleInLayout = $derived(!nameOnly && (activeLayoutMode !== 'focus' || compactView === 'preview' || regexTesterOpen));
  const workspaceGridTemplate = $derived.by(() => {
    if (nameOnly) {
      return scopePanelVisibleInLayout ? '280px minmax(0, 1fr)' : 'minmax(0, 1fr)';
    }

    if (activeLayoutMode === 'full') {
      return `280px minmax(360px, 3fr) 8px minmax(300px, var(--preview-width))`;
    }

    if (activeLayoutMode === 'split') {
      return `minmax(360px, 3fr) 8px minmax(300px, var(--preview-width))`;
    }

    return 'minmax(0, 1fr)';
  });

  function resetMatches() {
    matches = [];
    pendingMatchesRender = false;
    clearResultFlushTimer();
    matchesVersion += 1;
  }

  function setReindexFeedback(filePath: string, active: boolean) {
    const nextPaths = new Set(reindexingPaths);
    if (active) {
      nextPaths.add(filePath);
    } else {
      nextPaths.delete(filePath);
    }
    reindexingPaths = nextPaths;
  }

  function scheduleReindexFeedbackClear(filePath: string) {
    const existingTimer = reindexFeedbackTimers.get(filePath);
    if (existingTimer) {
      clearTimeout(existingTimer);
    }

    const timer = setTimeout(() => {
      reindexFeedbackTimers.delete(filePath);
      setReindexFeedback(filePath, false);
    }, REINDEX_FEEDBACK_MS);
    reindexFeedbackTimers.set(filePath, timer);
  }

  function clearReindexFeedbackTimers() {
    for (const timer of reindexFeedbackTimers.values()) {
      clearTimeout(timer);
    }
    reindexFeedbackTimers.clear();
  }

  function appendMatches(nextMatches: SearchMatch[], immediateRender = false) {
    if (!nextMatches.length || matches.length >= MAX_DISPLAYED_MATCHES) return;

    const remainingCapacity = MAX_DISPLAYED_MATCHES - matches.length;
    const keptMatches = nextMatches.length > remainingCapacity ? nextMatches.slice(0, remainingCapacity) : nextMatches;

    for (let index = 0; index < keptMatches.length; index += 1000) {
      matches.push(...keptMatches.slice(index, index + 1000));
    }

    pendingMatchesRender = true;
    if (!immediateRender) {
      scheduleResultFlush();
      return;
    }

    flushQueuedMatches();
  }

  function renderPendingMatches() {
    if (!pendingMatchesRender) return;

    pendingMatchesRender = false;
    matchesVersion += 1;
  }

  type DismissedUpdate = {
    tagName: string;
    dismissedUntil: number;
  };

  function dismissedUpdate(): DismissedUpdate | null {
    const storedDismissal = localStorage.getItem(DISMISSED_UPDATE_KEY);
    if (!storedDismissal) return null;

    try {
      const dismissal = JSON.parse(storedDismissal) as Partial<DismissedUpdate>;
      if (typeof dismissal.tagName !== 'string' || typeof dismissal.dismissedUntil !== 'number') {
        localStorage.removeItem(DISMISSED_UPDATE_KEY);
        return null;
      }

      return {
        tagName: dismissal.tagName,
        dismissedUntil: dismissal.dismissedUntil
      };
    } catch {
      localStorage.removeItem(DISMISSED_UPDATE_KEY);
      return null;
    }
  }

  function updateIsDismissed(tagName: string) {
    const dismissal = dismissedUpdate();
    if (!dismissal || dismissal.tagName !== tagName) return false;
    if (dismissal.dismissedUntil > Date.now()) return true;

    localStorage.removeItem(DISMISSED_UPDATE_KEY);
    return false;
  }

  async function checkForAvailableUpdate(manual = false) {
    if (!networkSettings?.update_checks) {
      if (manual) errorMessage = 'Update checks are disabled or unavailable in Settings → Network.';
      return;
    }
    try {
      const currentVersion = await getVersion();
      if (!networkSettings?.update_checks) return;
      const update = await getAvailableUpdate(currentVersion);
      if (!networkSettings?.update_checks) return;
      if (!update) {
        if (manual) {
          availableUpdate = null;
          errorMessage = `Searchmonkey ${currentVersion} is up to date.`;
        }
        return;
      }

      if (!manual && updateIsDismissed(update.tagName)) {
        return;
      }

      if (manual) {
        localStorage.removeItem(DISMISSED_UPDATE_KEY);
        errorMessage = '';
      }
      availableUpdate = update;
    } catch (error) {
      console.warn('[searchmonkey] update check failed', error);
      if (manual) {
        errorMessage = normalizeError(error);
      }
    }
  }

  function dismissUpdate() {
    if (availableUpdate) {
      localStorage.setItem(
        DISMISSED_UPDATE_KEY,
        JSON.stringify({
          tagName: availableUpdate.tagName,
          dismissedUntil: Date.now() + UPDATE_DISMISS_MS
        } satisfies DismissedUpdate)
      );
    }
    availableUpdate = null;
  }

  function openUpdateDownload() {
    if (!availableUpdate) return;
    void openUrl(availableUpdate.downloadUrl).catch(() => {
      if (availableUpdate) {
        void openUrl(availableUpdate.releaseUrl).catch(() => {});
      }
    });
  }

  function openUpdateReleaseNotes() {
    if (!availableUpdate) return;
    void openUrl(availableUpdate.releaseUrl).catch(() => {});
  }

  function applyCliLaunch(request: CliLaunchRequest) {
    if (request.query !== null) query = request.query;
    if (request.path !== null) path = request.path;

    const includeGlobs = request.globs.filter((glob) => !glob.startsWith('!'));
    const excludeGlobs = request.globs.filter((glob) => glob.startsWith('!')).map((glob) => glob.slice(1));
    includePatterns = includeGlobs;
    excludePatterns = excludeGlobs;
    contextLines = request.context_lines ?? 0;
    options = {
      ...options,
      regex: request.regex,
      search_mode: request.regex ? 'regex' : 'literal',
      case_sensitive: request.case_sensitive,
      hidden: request.hidden,
      follow_symlinks: request.follow_symlinks,
      context_lines: request.context_lines ?? 0,
      respect_gitignore: !request.no_ignore
    };

    if (request.start) {
      if (isSearchActive(searchState)) {
        cliSearchQueued = true;
        void cancelSearch();
      } else {
        void startSearch();
      }
    }
  }

  async function initializeNetworkSettings() {
    try {
      networkSettings = await loadNetworkSettings();
    } catch (error) {
      networkSettingsError = normalizeError(error);
      return;
    }

    void checkForAvailableUpdate();
    if (!networkSettings.telemetry) return;

    const stored = loadTelemetryState();
    telemetryState = stored;
    if (!stored.prompted || !stored.consent) {
      telemetryFirstRun = true;
      telemetryDialogOpen = true;
      return;
    }

    const nextState = await syncTelemetryConsent(stored);
    if (!networkSettings.telemetry) return;
    telemetryState = nextState;
    if (hasPendingTelemetrySync(nextState)) {
      telemetryFirstRun = false;
      telemetryDialogOpen = true;
    }
  }

  async function changeNetworkSetting(key: keyof NetworkSettings, enabled: boolean) {
    if (!networkSettings || savingNetworkSettings) return;
    const previous = networkSettings;
    const next = { ...previous, [key]: enabled };
    savingNetworkSettings = true;
    networkSettingsError = '';
    try {
      await saveNetworkSettings(next);
      networkSettings = next;
      if (!next.update_checks) availableUpdate = null;
      if (!next.telemetry) {
        telemetryFirstRun = false;
        telemetryDialogOpen = false;
      }
    } catch (error) {
      networkSettingsError = normalizeError(error);
    } finally {
      savingNetworkSettings = false;
    }
  }

  let themePreference = $state<ThemePreference>('auto');
  let systemDark = $state(false);
  let linuxThemeDark = $state(false);
  let themeReady = $state(false);
  let linuxDesktop = false;

  function setThemePreference(preference: ThemePreference) {
    localStorage.setItem(THEME_STORAGE_KEY, preference);
    themePreference = preference;
  }

  let showPathQuery = $state(false);

  function setShowPathQuery(show: boolean) {
    saveShowPathQueryPreference(show);
    showPathQuery = show;
  }

  $effect(() => applyTheme(themePreference, systemDark || linuxThemeDark));

  $effect(() => {
    const preference = themePreference;
    if (themeReady && isTauri() && !linuxDesktop) {
      void setTheme(preference === 'auto' ? null : preference).catch(() => {});
    }
  });

  onMount(() => {
    const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
    linuxDesktop = isTauri() && /Linux/i.test(navigator.userAgent);
    themePreference = loadThemePreference();
    showPathQuery = loadShowPathQueryPreference();
    const syncTheme = () => {
      systemDark = systemTheme.matches;
      // XFCE can report a dark GTK theme without setting a desktop colour scheme.
      if (linuxDesktop) {
        void getCurrentWindow().theme()
          .then((theme) => { linuxThemeDark = theme === 'dark'; })
          .catch(() => {});
      }
    };
    const syncStoredTheme = (event: StorageEvent) => {
      if (event.key === THEME_STORAGE_KEY || event.key === null) {
        themePreference = loadThemePreference();
      }
      if (event.key === SHOW_PATH_QUERY_STORAGE_KEY || event.key === null) {
        showPathQuery = loadShowPathQueryPreference();
      }
    };
    syncTheme();
    systemTheme.addEventListener('change', syncTheme);
    window.addEventListener('focus', syncTheme);
    window.addEventListener('storage', syncStoredTheme);
    themeReady = true;

    const oneUpMedia = window.matchMedia('(max-width: 849px)');
    const fullMedia = window.matchMedia('(min-width: 1100px)');
    const syncConstraint = () => {
      oneUpConstrained = oneUpMedia.matches;
      fullModeAvailable = fullMedia.matches;
      if (oneUpMedia.matches && compactView === 'preview' && !selected && !regexTesterOpen) {
        compactView = 'results';
      }
    };
    const syncAppVisibility = () => {
      appVisible = document.visibilityState === 'visible' && document.hasFocus();
    };

    syncConstraint();
    syncAppVisibility();
    oneUpMedia.addEventListener('change', syncConstraint);
    fullMedia.addEventListener('change', syncConstraint);
    document.addEventListener('visibilitychange', syncAppVisibility);
    window.addEventListener('focus', syncAppVisibility);
    window.addEventListener('blur', syncAppVisibility);

    recentSearches = loadCriteria(RECENT_SEARCHES_KEY);
    savedSearches = loadCriteria(SAVED_SEARCHES_KEY);
    fileOpenersConfig = loadFileOpenersConfig();
    void initializeNetworkSettings();
    void listen('open-improve-searchmonkey', () => {
      openTelemetryPreferences();
    }).then((unlisten) => {
      improveMenuEventUnlisten = unlisten;
    });
    void listen('open-file-opening-settings', () => {
      fileOpenersDialogOpen = true;
    }).then((unlisten) => {
      fileOpenersMenuEventUnlisten = unlisten;
    });
    void listen('open-about-searchmonkey', () => {
      aboutDialogOpen = true;
    }).then((unlisten) => {
      aboutMenuEventUnlisten = unlisten;
    });
    void listen('open-regex-cheat-sheet', () => {
      regexCheatSheetOpen = true;
    }).then((unlisten) => {
      regexCheatSheetMenuEventUnlisten = unlisten;
    });
    void listen('open-release-notes', () => {
      void openUrl(RELEASE_NOTES_URL).catch(() => {});
    }).then((unlisten) => {
      releaseNotesMenuEventUnlisten = unlisten;
    });
    void listen('open-searchmonkey-website', () => {
      void openUrl(WEBSITE_URL).catch(() => {});
    }).then((unlisten) => {
      websiteMenuEventUnlisten = unlisten;
    });
    void listen('open-report-issue', () => {
      void openUrl(REPORT_ISSUE_URL).catch(() => {});
    }).then((unlisten) => {
      reportIssueMenuEventUnlisten = unlisten;
    });
    void listen('check-for-updates', () => {
      void checkForAvailableUpdate(true);
    }).then((unlisten) => {
      checkForUpdatesMenuEventUnlisten = unlisten;
    });
    void listen<string | null>('open-manage-plugins', (event) => {
      pluginDialogSelection = event.payload ?? null;
      pluginDialogPage = 'installed';
      pluginDialogOpen = true;
      void refreshPluginStatus();
    }).then((unlisten) => {
      managePluginsMenuEventUnlisten = unlisten;
    });
    void listen('open-install-plugin', () => {
      pluginDialogSelection = null;
      pluginDialogPage = 'install';
      pluginDialogOpen = true;
      void refreshPluginStatus();
    }).then((unlisten) => {
      installPluginMenuEventUnlisten = unlisten;
    });
    void listen('toggle-plugin-indexing', () => {
      void togglePluginIndexing();
    }).then((unlisten) => {
      togglePluginIndexingMenuEventUnlisten = unlisten;
    });
    void listen('rebuild-plugin-index', () => {
      void handleRebuildPluginIndex();
    }).then((unlisten) => {
      rebuildPluginIndexMenuEventUnlisten = unlisten;
    });
    void listen('open-plugin-folder', () => {
      void handleOpenPluginFolder();
    }).then((unlisten) => {
      openPluginFolderMenuEventUnlisten = unlisten;
    });
    void listen('app-auth-updated', () => {
      if (pluginDialogOpen || pluginStatus) {
        void refreshPluginStatus(true);
      }
    }).then((unlisten) => {
      appAuthUpdatedEventUnlisten = unlisten;
    });
    void listen<CliLaunchRequest>('cli-launch', (event) => {
      applyCliLaunch(event.payload);
    }).then((unlisten) => {
      cliLaunchEventUnlisten = unlisten;
    });
    void listen<string>('cli-launch-error', (event) => {
      errorMessage = `Command line: ${event.payload}`;
    }).then((unlisten) => {
      cliLaunchErrorEventUnlisten = unlisten;
    });
    void takeCliLaunch().then(async (request) => {
      if (!request) return;
      if (request.path === null && !path) {
        try {
          path = await homeDir();
        } catch {
          path = '/';
        }
      }
      applyCliLaunch(request);
    });

    homeDir()
      .then((home) => {
        defaultHomePath = home;
        if (!path) path = home;
      })
      .catch(() => {
        if (!path) path = '/';
      });
    if (pluginDialogOpen && appVisible) {
      void refreshPluginStatus();
    }
    syncPluginStatusPolling();

    return () => {
      systemTheme.removeEventListener('change', syncTheme);
      window.removeEventListener('focus', syncTheme);
      window.removeEventListener('storage', syncStoredTheme);
      document.removeEventListener('visibilitychange', syncAppVisibility);
      window.removeEventListener('focus', syncAppVisibility);
      window.removeEventListener('blur', syncAppVisibility);
      oneUpMedia.removeEventListener('change', syncConstraint);
      fullMedia.removeEventListener('change', syncConstraint);
      clearStatusPollTimer();
      clearPluginStatusPollTimer();
      clearPurchasePollTimer();
      clearElapsedTimer();
      clearResultFlushTimer();
      improveMenuEventUnlisten?.();
      improveMenuEventUnlisten = null;
      fileOpenersMenuEventUnlisten?.();
      fileOpenersMenuEventUnlisten = null;
      aboutMenuEventUnlisten?.();
      aboutMenuEventUnlisten = null;
      regexCheatSheetMenuEventUnlisten?.();
      regexCheatSheetMenuEventUnlisten = null;
      releaseNotesMenuEventUnlisten?.();
      releaseNotesMenuEventUnlisten = null;
      websiteMenuEventUnlisten?.();
      websiteMenuEventUnlisten = null;
      reportIssueMenuEventUnlisten?.();
      reportIssueMenuEventUnlisten = null;
      checkForUpdatesMenuEventUnlisten?.();
      checkForUpdatesMenuEventUnlisten = null;
      managePluginsMenuEventUnlisten?.();
      managePluginsMenuEventUnlisten = null;
      installPluginMenuEventUnlisten?.();
      installPluginMenuEventUnlisten = null;
      togglePluginIndexingMenuEventUnlisten?.();
      togglePluginIndexingMenuEventUnlisten = null;
      rebuildPluginIndexMenuEventUnlisten?.();
      rebuildPluginIndexMenuEventUnlisten = null;
      openPluginFolderMenuEventUnlisten?.();
      openPluginFolderMenuEventUnlisten = null;
      cliLaunchEventUnlisten?.();
      cliLaunchEventUnlisten = null;
      cliLaunchErrorEventUnlisten?.();
      cliLaunchErrorEventUnlisten = null;
      appAuthUpdatedEventUnlisten?.();
      appAuthUpdatedEventUnlisten = null;
      clearReindexFeedbackTimers();
      void cleanupSearchListeners();
    };
  });

  function shouldPollPluginStatus() {
    return pluginDialogOpen && appVisible;
  }

  function pluginStatusPollMs() {
    if (!pluginStatus) return PLUGIN_STATUS_ACTIVE_POLL_MS;
    const totalQueued = pluginStatus.plugin_summaries.reduce((sum, summary) => sum + summary.queued_count, 0);
    const totalProcessing = pluginStatus.plugin_summaries.reduce((sum, summary) => sum + summary.processing_count, 0);
    if (pluginStatus.plugin_state === 'working' && totalProcessing > 0) return PLUGIN_STATUS_HEAVY_POLL_MS;
    if (pluginStatus.plugin_state === 'working' || totalQueued > 0 || pluginStatus.search_active) {
      return PLUGIN_STATUS_ACTIVE_POLL_MS;
    }
    return PLUGIN_STATUS_IDLE_POLL_MS;
  }

  function startPluginStatusPolling() {
    clearPluginStatusPollTimer();
    if (!shouldPollPluginStatus()) return;
    pluginStatusPollTimer = setTimeout(() => {
      pluginStatusPollTimer = null;
      void refreshPluginStatus();
    }, pluginStatusPollMs());
  }

  function clearPluginStatusPollTimer() {
    if (!pluginStatusPollTimer) return;
    clearTimeout(pluginStatusPollTimer);
    pluginStatusPollTimer = null;
  }

  function syncPluginStatusPolling() {
    if (!shouldPollPluginStatus()) {
      clearPluginStatusPollTimer();
      return;
    }
    if (pluginStatusPollInFlight || pluginStatusPollTimer) return;
    startPluginStatusPolling();
  }

  function shouldPollPurchaseConnection() {
    return Boolean(networkSettings?.plugin_marketplace && pluginDialogOpen && pluginStatus?.purchase_connection.state === 'pending');
  }

  function clearPurchasePollTimer() {
    if (!purchasePollTimer) return;
    clearTimeout(purchasePollTimer);
    purchasePollTimer = null;
  }

  function startPurchasePollTimer() {
    clearPurchasePollTimer();
    if (!shouldPollPurchaseConnection()) return;
    purchasePollTimer = setTimeout(() => {
      purchasePollTimer = null;
      void pollPendingPurchaseConnection();
    }, 1000);
  }

  $effect(() => {
    if (pluginDialogOpen && appVisible && !pluginStatus) {
      void refreshPluginStatus();
      return;
    }
    syncPluginStatusPolling();
    if (shouldPollPurchaseConnection()) {
      if (!purchasePollInFlight && !purchasePollTimer) startPurchasePollTimer();
    } else {
      clearPurchasePollTimer();
    }
  });

  async function refreshPluginStatus(force = false) {
    if ((!force && !shouldPollPluginStatus()) || pluginStatusPollInFlight) return;
    pluginStatusPollInFlight = true;
    try {
      pluginStatus = await getPluginIndexSummary();
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    } finally {
      pluginStatusPollInFlight = false;
      clearPluginStatusPollTimer();
      if (shouldPollPluginStatus()) startPluginStatusPolling();
      if (shouldPollPurchaseConnection()) startPurchasePollTimer();
    }
  }

  async function togglePluginIndexing() {
    try {
      pluginStatus = await setPluginIndexPaused(!(pluginStatus?.paused ?? false));
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function handleRebuildPluginIndex() {
    try {
      pluginStatus = await rebuildPluginIndex();
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function handleOpenPluginFolder() {
    try {
      await openFilePath({ path: await pluginFolderPath() });
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function openSpecificPluginFolder(targetPath: string) {
    try {
      await openFilePath({ path: targetPath });
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function refreshSupportedPluginFiles(pluginId: string) {
    try {
      pluginStatus = await refreshPluginSupportedFiles(pluginId);
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function resetSelectedPluginCache(pluginId: string) {
    try {
      pluginStatus = await resetPluginCache(pluginId);
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function installPluginArchive(archivePath: string) {
    try {
      const result = await installPluginPackage(archivePath);
      pluginStatus = result.status;
      pluginDialogSelection = result.plugin_id;
      pluginDialogPage = 'installed';
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function refreshPurchases() {
    try {
      pluginStatus = await refreshPurchaseEntitlements();
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function startPurchaseVerification(email: string) {
    try {
      pluginStatus = await startPurchaseEmailVerification(email);
      pluginStatusError = '';
      pluginDialogOpen = true;
      void pollPendingPurchaseConnection();
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function pollPendingPurchaseConnection() {
    if (!shouldPollPurchaseConnection() || purchasePollInFlight) return;
    purchasePollInFlight = true;
    try {
      pluginStatus = await pollPurchaseConnection();
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    } finally {
      purchasePollInFlight = false;
      if (shouldPollPurchaseConnection()) startPurchasePollTimer();
    }
  }

  async function disconnectPurchases() {
    try {
      pluginStatus = await disconnectPurchaseConnection();
      pluginStatusError = '';
      pluginDialogOpen = true;
      clearPurchasePollTimer();
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function installMarketplacePlugin(pluginId: string) {
    if (marketplaceInstallInFlight) return;
    marketplaceInstallInFlight = true;
    try {
      const result = await installPurchasedPlugin(pluginId);
      pluginStatus = result.status;
      pluginDialogSelection = result.plugin_id;
      pluginDialogPage = 'installed';
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
      await refreshPluginStatus(true).catch(() => {});
      throw error;
    } finally {
      marketplaceInstallInFlight = false;
    }
  }

  async function retryPluginFailure(sourcePath: string) {
    try {
      pluginStatus = await queuePluginScan(sourcePath);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function revealPluginFailure(sourcePath: string) {
    try {
      await revealFilePath(sourcePath);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function openPluginFailure(sourcePath: string) {
    try {
      await openFilePath({ path: sourcePath });
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function ignorePluginFailure(sourcePath: string, pluginId: string) {
    try {
      pluginStatus = await ignorePluginIssue(sourcePath, pluginId);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function unignorePluginFailure(sourcePath: string, pluginId: string) {
    try {
      pluginStatus = await unignorePluginIssue(sourcePath, pluginId);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function retryPluginIssueCategory(pluginId: string, errorCode: string) {
    try {
      pluginStatus = await retryPluginIssueType(pluginId, errorCode);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function ignorePluginIssueCategory(pluginId: string, errorCode: string) {
    try {
      pluginStatus = await ignorePluginIssueType(pluginId, errorCode);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function autoIgnorePluginIssueCategory(pluginId: string, errorCode: string, enabled: boolean) {
    try {
      pluginStatus = await setPluginIssueTypeAutoIgnore(pluginId, errorCode, enabled);
      pluginStatusError = '';
    } catch (error) {
      pluginStatusError = normalizeError(error);
      throw error;
    }
  }

  async function activatePluginVersion(pluginId: string, version: string) {
    try {
      pluginStatus = await setActivePluginVersion(pluginId, version);
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
      await refreshPluginStatus(true).catch(() => {});
      throw error;
    }
  }

  async function removePluginVersion(pluginId: string, version: string) {
    try {
      pluginStatus = await uninstallPluginVersion(pluginId, version);
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
    }
  }

  async function updatePluginEnabled(pluginId: string, enabled: boolean) {
    try {
      pluginStatus = await setPluginEnabled(pluginId, enabled);
      pluginStatusError = '';
      pluginDialogOpen = true;
    } catch (error) {
      pluginStatusError = normalizeError(error);
      await refreshPluginStatus(true).catch(() => {});
      throw error;
    }
  }

  function groupMatches(searchMatches: SearchMatch[]): FileResultGroup[] {
    const byPath = new Map<string, SearchMatch[]>();

    for (const match of searchMatches) {
      const fileMatches = byPath.get(match.path);
      if (fileMatches) {
        fileMatches.push(match);
      } else {
        byPath.set(match.path, [match]);
      }
    }

    return Array.from(byPath, ([filePath, fileMatches]) => ({
      path: filePath,
      matches: fileMatches
    }));
  }

  function sortGroups(
    resultGroups: FileResultGroup[],
    sortBy: SearchOptions['sort_by'],
    direction: SearchOptions['sort_direction']
  ) {
    const nextGroups = resultGroups.map((group) => ({ ...group, matches: [...group.matches] }));
    const multiplier = direction === 'desc' ? -1 : 1;
    const compareText = (left: string, right: string) =>
      left.localeCompare(right, undefined, { numeric: true, sensitivity: 'base' });

    if (sortBy === 'file_name') {
      return nextGroups.sort((a, b) => multiplier * compareText(filename(a.path), filename(b.path)));
    }

    if (sortBy === 'path') {
      return nextGroups.sort(
        (a, b) =>
          multiplier * compareText(parentPath(a.path), parentPath(b.path)) ||
          multiplier * compareText(filename(a.path), filename(b.path))
      );
    }

    if (sortBy === 'modified_date') {
      return nextGroups.sort(
        (a, b) => multiplier * ((a.matches[0]?.modified_secs ?? 0) - (b.matches[0]?.modified_secs ?? 0))
      );
    }

    if (sortBy === 'match_count') {
      return nextGroups.sort(
        (a, b) => multiplier * (a.matches.length - b.matches.length) || compareText(a.path, b.path)
      );
    }

    if (sortBy === 'file_size') {
      return nextGroups.sort(
        (a, b) => multiplier * ((a.matches[0]?.file_size ?? 0) - (b.matches[0]?.file_size ?? 0)) || a.path.localeCompare(b.path)
      );
    }

    return nextGroups;
  }

  function formatCount(count: number) {
    return new Intl.NumberFormat().format(count);
  }

  function includePatternsForType() {
    if (options.file_type === 'all') return [];
    if (options.file_type === 'custom') {
      return options.custom_file_type
        .split(',')
        .map((pattern) => pattern.trim())
        .flatMap((pattern) => customFileTypePattern(pattern));
    }

    return FILE_TYPE_PATTERNS[options.file_type] ?? [];
  }

  function customFileTypePattern(pattern: string) {
    if (!pattern) return [];
    if (pattern.includes('*')) return [normalizeGlobPattern(pattern)];

    const mimePatterns: Record<string, string[]> = {
      'application/json': ['*.json'],
      'application/javascript': ['*.js'],
      'application/typescript': ['*.ts'],
      'application/xml': ['*.xml'],
      'text/plain': ['*.txt'],
      'text/markdown': ['*.md', '*.markdown'],
      'text/csv': ['*.csv'],
      'text/tab-separated-values': ['*.tsv'],
      'text/x-python': ['*.py'],
      'text/x-rust': ['*.rs'],
      'text/x-go': ['*.go']
    };

    if (pattern === 'text/*') return FILE_TYPE_PATTERNS.text;
    if (pattern === 'application/*') return ['*.json', '*.js', '*.ts', '*.xml', '*.toml', '*.yaml', '*.yml'];

    return mimePatterns[pattern.toLowerCase()] ?? [];
  }

  function searchModeRegex() {
    return options.search_mode === 'regex' || options.regex;
  }

  function setSearchMode(mode: SearchOptions['search_mode']) {
    options.search_mode = mode;
    options.regex = mode === 'regex';
  }

  function currentCriteria(
    name = query.trim() || pathQuery.trim() || filename(path.trim()) || 'Untitled search',
    settings = { includeFilters: true, includePath: true, includeOptions: true }
  ): SearchCriteria {
    return {
      id: `${Date.now()}:${Math.random().toString(16).slice(2)}`,
      name,
      query,
      pathQuery,
      path: settings.includePath ? path : '',
      includePatterns: settings.includeFilters ? [...includePatterns] : [],
      excludePatterns: settings.includeFilters ? [...excludePatterns] : [],
      options: settings.includeOptions ? snapshotSearchOptions() : defaultSearchOptions()
    };
  }

  function snapshotSearchOptions(): SearchOptions {
    return {
      regex: options.regex,
      case_sensitive: options.case_sensitive,
      hidden: options.hidden,
      follow_symlinks: options.follow_symlinks,
      multiline: options.multiline,
      context_lines: options.context_lines,
      min_file_size: options.min_file_size,
      max_file_size: options.max_file_size,
      modified_after: options.modified_after,
      search_supported_documents: options.search_supported_documents,
      skip_binary: options.skip_binary,
      encoding: options.encoding,
      max_matches: options.max_matches,
      respect_gitignore: options.respect_gitignore,
      ignore_node_modules: options.ignore_node_modules,
      ignore_build_artifacts: options.ignore_build_artifacts,
      search_mode: options.search_mode,
      modified_preset: options.modified_preset,
      modified_custom_days: options.modified_custom_days,
      file_type: options.file_type,
      custom_file_type: options.custom_file_type,
      sort_by: options.sort_by,
      sort_direction: options.sort_direction,
      show_line_numbers: options.show_line_numbers,
      group_by_file: options.group_by_file
    };
  }

  function applyCriteria(criteria: SearchCriteria | undefined) {
    if (!criteria) return;

    query = criteria.query;
    pathQuery = criteria.pathQuery ?? '';
    path = criteria.path;
    includePatterns = [...criteria.includePatterns];
    excludePatterns = [...criteria.excludePatterns];
    options = { ...defaultSearchOptions(), ...criteria.options };
    contextLines = options.context_lines;
  }

  function normalizedPathForCompare(filePath: string) {
    return filePath.trim().replace(/[/\\]+$/, '');
  }

  function truncatePresetName(name: string) {
    if (name.length <= 48) return name;
    return `${name.slice(0, 45).trim()}...`;
  }

  function suggestedPresetName() {
    const cleanQuery = query.trim().replace(/\s+/g, ' ');
    if (cleanQuery) {
      const queryName = options.search_mode === 'regex' ? `${cleanQuery} regex` : cleanQuery;
      return truncatePresetName(queryName);
    }

    if (pathQuery.trim()) return truncatePresetName(pathQuery.trim());

    const cleanPath = path.trim();
    const cleanHome = normalizedPathForCompare(defaultHomePath);
    if (cleanPath && normalizedPathForCompare(cleanPath) !== cleanHome) {
      return `${filename(cleanPath)} search`;
    }

    return 'My Search';
  }

  function openSaveDialog() {
    saveSearchName = suggestedPresetName();
    saveIncludeFilters = true;
    saveIncludePath = true;
    saveIncludeOptions = true;
    saveDialogOpen = true;
  }

  function saveCurrentCriteria() {
    const cleanName = saveSearchName.trim() || suggestedPresetName();
    const criteria = currentCriteria(cleanName, {
      includeFilters: saveIncludeFilters,
      includePath: saveIncludePath,
      includeOptions: saveIncludeOptions
    });
    savedSearches = [criteria, ...savedSearches.filter((search) => search.name !== criteria.name)].slice(0, 20);
    saveCriteria(SAVED_SEARCHES_KEY, savedSearches);
    saveDialogOpen = false;
  }

  function renameSavedSearch(criteria: SearchCriteria) {
    const nextName = window.prompt('Rename preset', criteria.name)?.trim();
    if (!nextName) return;

    savedSearches = savedSearches.map((search) => (search.id === criteria.id ? { ...search, name: nextName } : search));
    saveCriteria(SAVED_SEARCHES_KEY, savedSearches);
  }

  function deleteSavedSearch(criteria: SearchCriteria) {
    if (!window.confirm(`Delete "${criteria.name}"?`)) return;

    savedSearches = savedSearches.filter((search) => search.id !== criteria.id);
    saveCriteria(SAVED_SEARCHES_KEY, savedSearches);
  }

  function rememberRecentSearch() {
    const criteria = currentCriteria();
    recentSearches = [
      criteria,
      ...recentSearches.filter(
        (search) =>
          search.query !== criteria.query ||
          search.pathQuery !== criteria.pathQuery ||
          search.path !== criteria.path ||
          !sameStringArray(search.includePatterns, criteria.includePatterns) ||
          !sameStringArray(search.excludePatterns, criteria.excludePatterns)
      )
    ].slice(0, 12);
    saveCriteria(RECENT_SEARCHES_KEY, recentSearches);
  }

  function loadCriteria(key: string) {
    try {
      const parsed = JSON.parse(localStorage.getItem(key) ?? '[]');
      if (!Array.isArray(parsed)) return [];
      return parsed.map((criteria) => ({
        ...criteria,
        pathQuery: typeof criteria.pathQuery === 'string' ? criteria.pathQuery : '',
        includePatterns: Array.isArray(criteria.includePatterns) ? criteria.includePatterns : [],
        excludePatterns: Array.isArray(criteria.excludePatterns) ? criteria.excludePatterns : [],
        options: { ...defaultSearchOptions(), ...criteria.options }
      }));
    } catch {
      return [];
    }
  }

  function saveCriteria(key: string, criteria: SearchCriteria[]) {
    localStorage.setItem(key, JSON.stringify(criteria));
  }

  function openTelemetryPreferences() {
    telemetryState = loadTelemetryState();
    telemetryFirstRun = false;
    telemetryDialogOpen = true;
  }

  function closeTelemetryPreferences() {
    if (telemetryFirstRun) return;
    telemetryDialogOpen = false;
  }

  function closeAboutDialog() {
    aboutDialogOpen = false;
  }

  function closeRegexCheatSheet() {
    regexCheatSheetOpen = false;
  }

  function handleTelemetrySaved(nextState: TelemetryState) {
    telemetryState = nextState;
    telemetryFirstRun = false;
    telemetryDialogOpen = false;
  }

  function hasPendingTelemetrySync(state: TelemetryState) {
    return Boolean(state.consent && state.lastSubmittedConsent !== state.consent);
  }

  function sameStringArray(a: string[], b: string[]) {
    return a.length === b.length && a.every((value, index) => value === b[index]);
  }

  function sameMatch(a: SearchMatch, b: SearchMatch) {
    return a.path === b.path && a.line_number === b.line_number && a.line_text === b.line_text;
  }

  function previewTargetPath(match: SearchMatch) {
    return match.preview_path?.trim() || match.path;
  }

  function previewFor(filePath: string, filePreview: PreviewState['filePreview']) {
    const activeSelection = selected;
    const viewportStart = filePreview?.start_line ?? previewViewport?.start ?? 0;
    const viewportEnd = filePreview?.end_line ?? previewViewport?.end ?? 0;
    const visibleMatches =
      viewportStart && viewportEnd
        ? matches.filter(
            (match) =>
              match.path === filePath &&
              match.line_number >= viewportStart &&
              match.line_number <= viewportEnd
          )
        : [];

    return {
      filePath,
      thumbnailPath: activeSelection?.preview_path ? activeSelection.path : '',
      filePreview,
      matches: visibleMatches,
      activeMatchIndex: selectedIndex,
      activeMatch: activeSelection
    };
  }

  function normalizeError(error: unknown) {
    if (typeof error === 'string') return error;
    if (error instanceof Error) return error.message;
    return 'Search failed. Check the folder path and search options.';
  }

  function backendStateToUiState(state: SearchStatusChangedEvent['state']): SearchState {
    if (state === 'Starting') return 'starting';
    if (state === 'Running') return 'running';
    if (state === 'Cancelling') return 'cancelling';
    if (state === 'Completed') return 'completed';
    if (state === 'Cancelled') return 'cancelled';
    return 'failed';
  }

  function isSearchActive(state: SearchState) {
    return state === 'starting' || state === 'running' || state === 'cancelling';
  }

  function isTerminalBackendState(state: SearchStatusChangedEvent['state']) {
    return state === 'Completed' || state === 'Cancelled' || state === 'Failed';
  }

  function startStatusPolling(searchId: number) {
    clearStatusPollTimer();
    void refreshSearchStatus(searchId);
    searchStatusPollTimer = setInterval(() => {
      void refreshSearchStatus(searchId);
    }, SEARCH_STATUS_POLL_MS);
  }

  async function refreshSearchStatus(searchId: number) {
    if (searchId !== activeSearchId || statusPollInFlight) return;

    statusPollInFlight = true;
    try {
      const status = await getSearchStatus(searchId);
      if (searchId !== activeSearchId) return;

      backendMatchCount = status.total_matches;
      searchState = backendStateToUiState(status.state);
      if (status.error_message) errorMessage = status.error_message;
      await pullResults(searchId, isTerminalBackendState(status.state));

      if (isTerminalBackendState(status.state)) {
        await finishSearch(searchId, status.state, status.total_matches, status.error_message);
      }
    } catch (error) {
      if (searchId !== activeSearchId) return;
      errorMessage = normalizeError(error);
      searchState = 'failed';
      clearStatusPollTimer();
      stopElapsedTimer();
    } finally {
      statusPollInFlight = false;
    }
  }

  async function finishSearch(
    searchId: number,
    state: SearchStatusChangedEvent['state'],
    totalMatches: number,
    statusError: string | null = null
  ) {
    if (searchId !== activeSearchId || finishingSearchId === searchId) return;

    finishingSearchId = searchId;
    clearStatusPollTimer();
    searchState = backendStateToUiState(state);
    backendMatchCount = totalMatches;
    if (statusError) errorMessage = statusError;
    await pullResults(searchId, true);
    flushQueuedMatches();
    console.info(
      `[searchmonkey] search ${searchId} ${state}: backend_total=${backendMatchCount}, displayed=${matches.length}`
    );
    activeSearchId = null;
    finishingSearchId = null;
    void cleanupSearchListeners();
    stopElapsedTimer();
    if (cliSearchQueued) {
      cliSearchQueued = false;
      void startSearch();
    }
  }

  async function pullResults(searchId: number, immediateRender = false) {
    if (searchId !== activeSearchId) return;
    if (resultPullPromise) {
      pendingResultPull = true;
      await resultPullPromise;
      if (searchId === activeSearchId && pendingResultPull) {
        await pullResults(searchId, immediateRender);
      }
      return;
    }

    resultPullPromise = drainResults(searchId, immediateRender);
    try {
      await resultPullPromise;
    } catch (error) {
      if (searchId !== activeSearchId) return;
      errorMessage = normalizeError(error);
      searchState = 'failed';
      stopElapsedTimer();
    } finally {
      resultPullPromise = null;
    }
  }

  async function drainResults(searchId: number, immediateRender: boolean): Promise<void> {
    do {
      pendingResultPull = false;
      const nextMatches = await getResults(searchId, matches.length, 1000);
      if (searchId !== activeSearchId) return;
      appendMatches(nextMatches, immediateRender);
      if (nextMatches.length < 1000 || matches.length >= MAX_DISPLAYED_MATCHES) break;
    } while (true);

    if (pendingResultPull && searchId === activeSearchId && matches.length < MAX_DISPLAYED_MATCHES) {
      await drainResults(searchId, immediateRender);
    }
  }

  function handleSearchBufferUpdated(event: SearchBufferUpdatedEvent) {
    if (event.search_id !== activeSearchId) {
      console.warn(`[searchmonkey] ignored buffer update for search ${event.search_id}; active=${activeSearchId}`);
      return;
    }

    backendMatchCount = event.total_matches;
    void pullResults(event.search_id);
  }

  async function handleSearchStatusChanged(event: SearchStatusChangedEvent) {
    if (event.search_id !== activeSearchId) {
      console.warn(`[searchmonkey] ignored status for search ${event.search_id}; active=${activeSearchId}`);
      return;
    }

    searchState = backendStateToUiState(event.state);

    if (isTerminalBackendState(event.state)) {
      try {
        const status = await getSearchStatus(event.search_id);
        if (event.search_id !== activeSearchId) return;
        await finishSearch(event.search_id, status.state, status.total_matches, status.error_message);
      } catch (error) {
        if (event.search_id !== activeSearchId) return;
        errorMessage = normalizeError(error);
        await finishSearch(event.search_id, event.state, backendMatchCount);
      }
    }
  }

  async function startSearch() {
    if (isSearchActive(searchState)) return;
    await cleanupSearchListeners();

    const cleanQuery = query.trim();
    const cleanPathQuery = pathQuery.trim();
    const cleanPath = path.trim();

    if (!cleanQuery && !cleanPathQuery) {
      searchState = 'failed';
      errorMessage = 'Enter search text or a file or folder name before starting.';
      return;
    }

    if (!cleanPath) {
      searchState = 'failed';
      errorMessage = 'Choose a folder or file path before starting.';
      return;
    }

    const searchEncoding = options.encoding;
    nameOnly = !cleanQuery;
    if (nameOnly) {
      closeRegexTester();
      compactView = 'results';
    }
    searchState = 'starting';
    errorMessage = '';
    elapsedMs = 0;
    backendMatchCount = 0;
    resultPullPromise = null;
    pendingResultPull = false;
    statusPollInFlight = false;
    finishingSearchId = null;
    clearStatusPollTimer();
    startElapsedTimer();
    hasSearched = true;
    selected = null;
    resetMatches();
    clearResultFlushTimer();
    rememberRecentSearch();

    try {
      searchUnlisteners = [
        await listenSearchBufferUpdated(handleSearchBufferUpdated),
        await listenSearchStatusChanged(handleSearchStatusChanged)
      ];
      const includeFromType = includePatternsForType();
      const { searchId, encoding } = await startSearchCommand(
        {
          query: cleanQuery,
          path_query: cleanPathQuery,
          path: cleanPath,
          regex: searchModeRegex(),
          case_sensitive: options.case_sensitive,
          hidden: options.hidden,
          include_patterns: [...normalizeIncludePatterns(includePatterns), ...includeFromType],
          exclude_patterns: normalizeExcludePatterns(excludePatterns),
          follow_symlinks: options.follow_symlinks,
          multiline: options.multiline,
          context_lines: options.context_lines,
          min_file_size: options.min_file_size,
          max_file_size: options.max_file_size,
          modified_after: options.modified_after,
          search_supported_documents: options.search_supported_documents,
          skip_binary: options.skip_binary,
          encoding: searchEncoding,
          max_matches: options.max_matches,
          respect_gitignore: options.respect_gitignore,
          ignore_node_modules: options.ignore_node_modules,
          ignore_build_artifacts: options.ignore_build_artifacts
        }
      );
      resultEncoding = encoding;
      activeSearchId = searchId;
      const status = await getSearchStatus(searchId);
      backendMatchCount = status.total_matches;
      searchState = backendStateToUiState(status.state);
      await pullResults(searchId, isTerminalBackendState(status.state));
      if (isTerminalBackendState(status.state)) {
        await finishSearch(searchId, status.state, status.total_matches, status.error_message);
      } else {
        startStatusPolling(searchId);
      }
    } catch (error) {
      resetMatches();
      clearResultFlushTimer();
      clearStatusPollTimer();
      selected = null;
      activeSearchId = null;
      await cleanupSearchListeners();
      searchState = 'failed';
      stopElapsedTimer();
      errorMessage = normalizeError(error);
    }
  }

  async function cancelSearch() {
    if (activeSearchId === null || !isSearchActive(searchState)) return;

    searchState = 'cancelling';
    try {
      await cancelSearchCommand(activeSearchId);
    } catch (error) {
      errorMessage = normalizeError(error);
      searchState = 'failed';
      stopElapsedTimer();
    }
  }

  async function cleanupSearchListeners() {
    for (const unlisten of searchUnlisteners) {
      unlisten();
    }
    searchUnlisteners = [];
  }

  function handleGlobalKeydown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && !event.shiftKey && ['1', '2', '3'].includes(event.key)) {
      event.preventDefault();
      setLayoutMode(event.key === '1' ? 'focus' : event.key === '2' ? 'split' : 'full');
      return;
    }

    if (!nameOnly && (event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === 'r' && searchModeRegex()) {
      event.preventDefault();
      if (regexTesterOpen) {
        closeRegexTester();
      } else {
        openRegexTester();
      }
      return;
    }

    if (event.key === 'Escape' && compactView === 'preview') {
      event.preventDefault();
      closePreview();
      return;
    }

    if (isEditableTarget(event.target)) return;
    if (nameOnly && (event.key !== 'Enter' || (event.target instanceof Element && event.target.closest('button, summary, a')))) return;

    if ((event.key === 'Enter' || event.key === 'F4') && selected && (compactView === 'preview' || activeLayoutMode !== 'focus')) {
      event.preventDefault();
      selectFileMatchOffset(event.shiftKey ? -1 : 1);
      return;
    }

    if (event.key === 'Enter' && selected && compactView === 'results') {
      event.preventDefault();
      compactView = 'preview';
      return;
    }

    if (event.key === 'Enter') {
      event.preventDefault();
      void startSearch();
      return;
    }

    if (event.key === 'n' && matches.length) {
      event.preventDefault();
      selectOffset(event.shiftKey ? -1 : 1);
      return;
    }

    if (event.key === 'ArrowDown' && matches.length) {
      event.preventDefault();
      selectOffset(1);
      return;
    }

    if (event.key === 'ArrowUp' && matches.length) {
      event.preventDefault();
      selectOffset(-1);
      return;
    }
  }

  function handleContextMenu(event: MouseEvent) {
    if (!shouldAllowNativeContextMenu(event.target)) {
      event.preventDefault();
    }
  }

  function selectMatch(match: SearchMatch) {
    scheduleResultFlush(SEARCH_RESULT_FLUSH_WHILE_PREVIEW_LOADING_MS);
    previewViewport = updateViewportForMatch(match);
    selected = match;
    compactView = 'preview';
  }

  function isEditableTarget(target: EventTarget | null) {
    if (!(target instanceof HTMLElement)) return false;
    const tagName = target.tagName.toLowerCase();
    return tagName === 'input' || tagName === 'textarea' || tagName === 'select' || target.isContentEditable;
  }

  function openerPath(filePath: string) {
    const normalizedPath = filePath.trim();
    if (!normalizedPath) return '';
    if (/^(?:[a-zA-Z]:[\\/]|\/|\\\\)/.test(normalizedPath)) return normalizedPath;

    return `${path.replace(/[\\/]+$/, '')}/${normalizedPath.replace(/^[\\/]+/, '')}`;
  }

  async function openFile(filePath: string, line?: number, column?: number) {
    const targetPath = openerPath(filePath);
    if (!targetPath) return;

    const contextualMatch = line ? null : selected?.path === filePath ? selected : null;
    const targetLine = line ?? contextualMatch?.line_number;
    const targetColumn = column ?? (contextualMatch?.submatches[0]?.start ?? 0) + 1;
    const opener = openerForPath(targetPath, fileOpenersConfig);
    const parsedOpener = opener ? parseCommandTemplate(opener.template) : null;

    try {
      await openFilePath({
        path: targetPath,
        line: targetLine,
        column: targetColumn,
        command: parsedOpener?.command,
        arguments: parsedOpener?.arguments
      });
    } catch (error) {
      errorMessage = normalizeError(error);
    }
  }

  async function revealFile(filePath: string) {
    const targetPath = openerPath(filePath);
    if (!targetPath) return;

    try {
      await revealFilePath(targetPath);
    } catch (error) {
      errorMessage = normalizeError(error);
    }
  }

  async function reindexMatchFile(match: SearchMatch) {
    const targetPath = match.path;
    setReindexFeedback(targetPath, true);
    try {
      pluginStatus = await queuePluginScan(targetPath);
      pluginStatusError = '';
      scheduleReindexFeedbackClear(targetPath);
    } catch (error) {
      const timer = reindexFeedbackTimers.get(targetPath);
      if (timer) {
        clearTimeout(timer);
        reindexFeedbackTimers.delete(targetPath);
      }
      setReindexFeedback(targetPath, false);
      const message = normalizeError(error);
      pluginStatusError = message;
      errorMessage = message;
    }
  }

  function selectOffset(offset: number) {
    if (!displayedMatches.length) return;

    const currentIndex = selectedIndex >= 0 ? selectedIndex : 0;
    const nextIndex = (currentIndex + offset + displayedMatches.length) % displayedMatches.length;
    const nextMatch = displayedMatches[nextIndex];
    scheduleResultFlush(SEARCH_RESULT_FLUSH_WHILE_PREVIEW_LOADING_MS);
    previewViewport = updateViewportForMatch(nextMatch);
    selected = nextMatch;
  }

  function selectFileOffset(offset: number, targetMatch: 'first' | 'last' = 'first') {
    if (!groups.length) return;

    const currentPath = selected?.path;
    const currentGroupIndex = currentPath ? groups.findIndex((group) => group.path === currentPath) : -1;
    const startIndex = currentGroupIndex >= 0 ? currentGroupIndex : 0;
    const nextGroupIndex = (startIndex + offset + groups.length) % groups.length;
    const nextGroup = groups[nextGroupIndex];
    const nextMatch = targetMatch === 'last' ? nextGroup?.matches.at(-1) : nextGroup?.matches[0];
    if (!nextMatch) return;

    scheduleResultFlush(SEARCH_RESULT_FLUSH_WHILE_PREVIEW_LOADING_MS);
    previewViewport = updateViewportForMatch(nextMatch);
    selected = nextMatch;
  }

  function selectFileMatchOffset(offset: number) {
    if (!selected) return;

    const current = selected;
    const group = groups.find((resultGroup) => resultGroup.path === current.path);
    if (!group?.matches.length) return;

    const currentIndex = selectedFileMatchIndex >= 0 ? selectedFileMatchIndex : 0;
    if (offset > 0 && currentIndex === group.matches.length - 1) {
      selectFileOffset(1);
      return;
    }

    if (offset < 0 && currentIndex === 0) {
      selectFileOffset(-1, 'last');
      return;
    }

    const nextIndex = currentIndex + offset;
    const nextMatch = group.matches[nextIndex];

    scheduleResultFlush(SEARCH_RESULT_FLUSH_WHILE_PREVIEW_LOADING_MS);
    previewViewport = updateViewportForMatch(nextMatch);
    selected = nextMatch;
  }

  function scheduleResultFlush(delay = previewIsLoading ? SEARCH_RESULT_FLUSH_WHILE_PREVIEW_LOADING_MS : SEARCH_RESULT_FLUSH_MS) {
    if (!pendingMatchesRender) return;

    if (resultFlushTimer) {
      if (delay === 0) {
        clearResultFlushTimer();
      } else {
        return;
      }
    }

    if (delay === 0) {
      flushQueuedMatches();
      return;
    }

    resultFlushTimer = setTimeout(() => {
      resultFlushTimer = null;
      flushQueuedMatches();
    }, delay);
  }

  function flushQueuedMatches() {
    clearResultFlushTimer();
    renderPendingMatches();
  }

  function clearResultFlushTimer() {
    if (!resultFlushTimer) return;

    clearTimeout(resultFlushTimer);
    resultFlushTimer = null;
  }

  function clearStatusPollTimer() {
    if (!searchStatusPollTimer) return;

    clearInterval(searchStatusPollTimer);
    searchStatusPollTimer = null;
  }

  function startElapsedTimer() {
    searchStartedAt = Date.now();
    clearElapsedTimer();
    elapsedTimer = setInterval(() => {
      elapsedMs = Date.now() - searchStartedAt;
    }, 100);
  }

  function stopElapsedTimer() {
    if (searchStartedAt) {
      elapsedMs = Date.now() - searchStartedAt;
    }
    clearElapsedTimer();
  }

  function clearElapsedTimer() {
    if (!elapsedTimer) return;
    clearInterval(elapsedTimer);
    elapsedTimer = null;
  }

  function updateViewportForMatch(match: SearchMatch) {
    const targetPath = previewTargetPath(match);
    const currentStart = previewViewport?.path === targetPath ? previewViewport.start : 0;
    const currentEnd = previewViewport?.path === targetPath ? previewViewport.end : 0;
    const selectedLine = match.line_number;
    const isVisible =
      selectedLine >= currentStart + PREVIEW_EDGE_MARGIN &&
      selectedLine <= currentEnd - PREVIEW_EDGE_MARGIN;

    if (isVisible) {
      return previewViewport;
    }

    const start = Math.max(1, selectedLine - PREVIEW_CONTEXT_LINES);
    const end = selectedLine + PREVIEW_CONTEXT_LINES;

    return { path: targetPath, start, end };
  }

  function clampPreviewWidth(width: number) {
    const workspaceWidth = workspaceElement?.getBoundingClientRect().width ?? 0;
    const scopeWidth = layoutMode === 'full' && scopePanelVisible ? 280 : 0;
    const splitterWidth = 8;
    const availableWidth = Math.max(0, workspaceWidth - scopeWidth - splitterWidth);
    const maxPreviewWidth = Math.max(260, availableWidth - 260);

    return Math.min(Math.max(width, 260), maxPreviewWidth);
  }

  function startPreviewResize(event: PointerEvent) {
    if (!workspaceElement) return;

    event.preventDefault();
    isResizingPreview = true;
    scopePanelVisible = window.matchMedia('(min-width: 1200px)').matches;

    const updatePreviewWidth = (moveEvent: PointerEvent) => {
      const rect = workspaceElement?.getBoundingClientRect();
      if (!rect) return;
      pendingPreviewWidth = clampPreviewWidth(rect.right - moveEvent.clientX);

      if (resizeFrame) return;
      resizeFrame = requestAnimationFrame(() => {
        resizeFrame = 0;
        previewWidth = pendingPreviewWidth;
      });
    };

    const stopPreviewResize = () => {
      isResizingPreview = false;
      if (resizeFrame) {
        cancelAnimationFrame(resizeFrame);
        resizeFrame = 0;
        previewWidth = pendingPreviewWidth;
      }
      window.removeEventListener('pointermove', updatePreviewWidth);
      window.removeEventListener('pointerup', stopPreviewResize);
    };

    window.addEventListener('pointermove', updatePreviewWidth);
    window.addEventListener('pointerup', stopPreviewResize, { once: true });
  }

  function closePreview() {
    compactView = 'results';
  }

  function openRegexTester() {
    if (activeLayoutMode === 'focus') {
      layoutMode = 'split';
    }
    regexTesterOpen = true;
    compactView = 'preview';
  }

  function closeRegexTester() {
    regexTesterOpen = false;
    compactView = 'results';
  }

  function toggleRegexTester() {
    if (regexTesterOpen) {
      closeRegexTester();
    } else {
      openRegexTester();
    }
  }

  function setLayoutMode(mode: 'focus' | 'split' | 'full') {
    if (oneUpConstrained && mode !== 'focus') {
      return;
    }

    if (mode === 'full' && !fullModeAvailable) {
      return;
    }

    layoutMode = mode;
    if (mode === 'focus') {
      compactView = 'results';
      regexTesterOpen = false;
    }
  }

  $effect(() => {
    if (oneUpConstrained && compactView === 'preview' && !selected && !regexTesterOpen) {
      compactView = 'results';
    }
  });

  $effect(() => {
    if (!searchModeRegex()) {
      closeRegexTester();
    }
  });

  $effect(() => {
    if (!selected) {
      loadedPreviewKey = '';
      previewLoadId += 1;
      previewError = '';
      previewData = null;
      previewViewport = null;
      previewIsLoading = false;
      return;
    }

    const filePath = previewTargetPath(selected);
    const nextViewport = updateViewportForMatch(selected);

    if (!nextViewport) return;

    const previewKey = `${filePath}:${nextViewport.start}:${nextViewport.end}:${resultEncoding}`;

    if (loadedPreviewKey === previewKey) {
      return;
    }

    const loadId = ++previewLoadId;
    loadedPreviewKey = previewKey;
    previewError = '';
    previewData = null;
    previewIsLoading = true;

    withTimeout(
      readFilePreview(filePath, nextViewport.start, nextViewport.end, resultEncoding),
      PREVIEW_LOAD_TIMEOUT_MS,
      'Preview is taking too long. Search is still usable; try another result or a smaller file.'
    )
      .then((filePreview) => {
        if (loadId !== previewLoadId) return;
        if (!selected || previewTargetPath(selected) !== filePath) return;
        previewData = filePreview;
        previewIsLoading = false;
        scheduleResultFlush(0);
      })
      .catch((error) => {
        if (loadId !== previewLoadId) return;
        if (!selected || previewTargetPath(selected) !== filePath) return;
        previewError = normalizeError(error);
        previewIsLoading = false;
        scheduleResultFlush(0);
      });
  });

  function withTimeout<T>(promise: Promise<T>, timeoutMs: number, message: string) {
    let timeoutId: ReturnType<typeof setTimeout>;
    const timeout = new Promise<never>((_, reject) => {
      timeoutId = setTimeout(() => reject(new Error(message)), timeoutMs);
    });

    return Promise.race([promise, timeout]).finally(() => clearTimeout(timeoutId));
  }
</script>

<svelte:head>
  <title>Searchmonkey III</title>
</svelte:head>

<svelte:window onkeydown={handleGlobalKeydown} oncontextmenu={handleContextMenu} />

<main class="app-shell" class:full-layout={activeLayoutMode === 'full'} class:has-update={Boolean(availableUpdate)}>
  <SearchBar
    bind:query
    bind:pathQuery
    pathQueryVisibleByDefault={showPathQuery}
    bind:options
    searching={isSearchActive(searchState)}
    {savedSearches}
    layoutMode={activeLayoutMode}
    availableLayoutModes={[...availableLayoutModes]}
    onFilters={scopePanelVisibleInLayout ? undefined : () => (filtersOpen = true)}
    onLayoutMode={setLayoutMode}
    onRegexTester={toggleRegexTester}
    onApplyCriteria={applyCriteria}
    onSaveRequest={openSaveDialog}
    onRenameCriteria={renameSavedSearch}
    onDeleteCriteria={deleteSavedSearch}
    onSearch={startSearch}
    onCancel={cancelSearch}
  />

  <div class="scope-summary" aria-label="Search scope">
    <div class="scope-path">
      <PathInput
        id="search-path-inline"
        bind:value={path}
        placeholder="/Users/name/project"
        includeHidden={options.hidden}
      />
    </div>
    <div class="mode-pills" aria-label="Search modes">
      <button
        type="button"
        class:active={options.search_mode === 'regex'}
        onclick={() => setSearchMode(options.search_mode === 'regex' ? 'literal' : 'regex')}
      >
        Regex
      </button>
      <button
        type="button"
        class:active={options.case_sensitive}
        onclick={() => (options.case_sensitive = !options.case_sensitive)}
      >
        Case
      </button>
      <button type="button" class:active={options.hidden} onclick={() => (options.hidden = !options.hidden)}>
        Hidden
      </button>
    </div>
  </div>

  {#if availableUpdate}
    <section class="update-cta" aria-live="polite" aria-label="Searchmonkey update available">
      <div class="update-copy">
        <strong>Searchmonkey {availableUpdate.tagName} is available.</strong>
        <span>You are running {availableUpdate.currentVersion}.</span>
      </div>
      <div class="update-actions">
        <button class="update-primary" type="button" title={availableUpdate.downloadName} onclick={openUpdateDownload}>
          Download update
        </button>
        <button class="update-secondary" type="button" onclick={openUpdateReleaseNotes}>
          Release notes
        </button>
        <button class="update-dismiss" type="button" aria-label={`Dismiss update ${availableUpdate.tagName}`} onclick={dismissUpdate}>
          x
        </button>
      </div>
    </section>
  {/if}

  <div class="results-toolbar" aria-label="Results actions">
    {#if nameOnly}
      <span>{groups.length} {groups.length === 1 ? 'result' : 'results'}</span>
    {:else}
      <span>{groups.length} files</span>
      <span>{displayedMatchCount} matches</span>
    {/if}
    <button type="button" onclick={() => (filtersOpen = true)}>Filters</button>
    {#if !nameOnly}
      <button type="button" disabled={!selected} onclick={() => (compactView = 'preview')}>Preview</button>
    {/if}
  </div>

  <div
    bind:this={workspaceElement}
    class:resizing={isResizingPreview}
    class:has-preview={Boolean(selected) || regexTesterOpen}
    class:show-preview={compactView === 'preview' || regexTesterOpen}
    class:layout-focus={activeLayoutMode === 'focus'}
    class:layout-split={activeLayoutMode === 'split'}
    class:layout-full={activeLayoutMode === 'full'}
    class="workspace"
    style:--preview-width={`${previewWidth}px`}
    style:grid-template-columns={workspaceGridTemplate}
  >
    {#if scopePanelVisibleInLayout}
      <ScopePanel
        bind:includePatterns
        bind:excludePatterns
        bind:contextLines
        bind:options
      />
    {/if}
    <ResultsPanel
      {groups}
      {query}
      searchPath={path}
      regex={searchModeRegex()}
      bind:options
      {selected}
      {reindexingPaths}
      state={searchState}
      {hasSearched}
      {nameOnly}
      onSelect={selectMatch}
      onOpen={openFile}
      onReveal={revealFile}
      onReindex={reindexMatchFile}
    />
    {#if sidePanelVisibleInLayout}
      <button
        type="button"
        aria-label="Resize results and preview panels"
        class="panel-resizer"
        onpointerdown={startPreviewResize}
      ></button>
      {#if regexTesterOpen && searchModeRegex()}
        <RegexTester
          bind:query
          bind:options
          samples={regexSamples}
          onClose={closeRegexTester}
        />
      {:else}
        <PreviewPanel
          {preview}
          errorMessage={previewError}
          activeFileMatchNumber={selectedFileMatchIndex + 1}
          activeFileMatchTotal={selectedFileMatchCount}
          canNavigateFiles={groups.length > 1}
          {reindexingPaths}
          drilldown={activeLayoutMode === 'focus'}
          onPrevious={() => selectFileMatchOffset(-1)}
          onNext={() => selectFileMatchOffset(1)}
          onPreviousFile={() => selectFileOffset(-1)}
          onNextFile={() => selectFileOffset(1)}
          onSelect={selectMatch}
          onOpen={openFile}
          onReveal={revealFile}
          onReindex={reindexMatchFile}
          onClose={closePreview}
        />
      {/if}
    {/if}
  </div>

  {#if filtersOpen}
    <div class="drawer-layer" role="presentation">
      <button
        class="drawer-backdrop"
        type="button"
        aria-label="Close filters"
        onclick={() => (filtersOpen = false)}
      ></button>
      <div
        class="filters-drawer"
        role="dialog"
        aria-modal="true"
        aria-label="Search filters"
        tabindex="-1"
      >
        <div class="drawer-header">
          <h2>Filters</h2>
          <button type="button" onclick={() => (filtersOpen = false)}>Close</button>
        </div>
        <ScopePanel
          bind:includePatterns
          bind:excludePatterns
          bind:contextLines
          bind:options
        />
      </div>
    </div>
  {/if}

  {#if saveDialogOpen}
    <div class="modal-layer" role="presentation">
      <button
        class="modal-backdrop"
        type="button"
        aria-label="Close save preset"
        onclick={() => (saveDialogOpen = false)}
      ></button>
      <div class="save-dialog" role="dialog" aria-modal="true" aria-label="Save preset">
        <form onsubmit={(event) => { event.preventDefault(); saveCurrentCriteria(); }}>
          <header>
            <h2>Save Preset</h2>
          </header>
          <div class="save-body">
            <div class="field">
              <label for="saved-search-name">Name</label>
              <input id="saved-search-name" type="text" bind:value={saveSearchName} placeholder="Name" autocomplete="off" />
            </div>
            <div class="remember-group" aria-labelledby="save-preset-remember">
              <p id="save-preset-remember">This preset will remember:</p>
              <label class="check-row">
                <input type="checkbox" bind:checked={saveIncludePath} />
                <span>Search location</span>
              </label>
              <label class="check-row">
                <input type="checkbox" bind:checked={saveIncludeFilters} />
                <span>Filters and regex</span>
              </label>
              <label class="check-row">
                <input type="checkbox" bind:checked={saveIncludeOptions} />
                <span>Layout and sorting</span>
              </label>
            </div>
          </div>
          <footer>
            <button type="button" onclick={() => (saveDialogOpen = false)}>Cancel</button>
            <button class="primary-save" type="submit">Save</button>
          </footer>
        </form>
      </div>
    </div>
  {/if}

  {#if telemetryDialogOpen && telemetryState}
    <TelemetryConsentDialog
      firstRun={telemetryFirstRun}
      syncEnabled={Boolean(networkSettings?.telemetry)}
      telemetry={telemetryState}
      onClose={closeTelemetryPreferences}
      onSaved={handleTelemetrySaved}
    />
  {/if}

  {#if fileOpenersDialogOpen}
    <SettingsDialog
      config={fileOpenersConfig}
      {themePreference}
      onThemeChanged={setThemePreference}
      {showPathQuery}
      onShowPathQueryChanged={setShowPathQuery}
      {networkSettings}
      {networkSettingsError}
      {savingNetworkSettings}
      onNetworkChanged={changeNetworkSetting}
      onClose={() => (fileOpenersDialogOpen = false)}
      onChanged={(config) => {
        fileOpenersConfig = config;
        saveFileOpenersConfig(config);
      }}
    />
  {/if}

  {#if aboutDialogOpen}
    <AboutDialog onClose={closeAboutDialog} />
  {/if}

  {#if regexCheatSheetOpen}
    <RegexCheatSheetDialog onClose={closeRegexCheatSheet} />
  {/if}

  {#if pluginDialogOpen}
    <PluginsDialog
      status={pluginStatus}
      selectedPluginId={pluginDialogSelection}
      initialPage={pluginDialogPage}
      onClose={() => {
        pluginDialogOpen = false;
        pluginDialogSelection = null;
        pluginDialogPage = 'installed';
      }}
      onRefresh={refreshPluginStatus}
      onOpenFolder={handleOpenPluginFolder}
      onRebuild={handleRebuildPluginIndex}
      onOpenPluginFolder={openSpecificPluginFolder}
      onRefreshPlugin={refreshSupportedPluginFiles}
      onResetPlugin={resetSelectedPluginCache}
      onSetPluginEnabled={updatePluginEnabled}
      onInstallPlugin={installPluginArchive}
      onInstallMarketplacePlugin={installMarketplacePlugin}
      onStartPurchaseVerification={startPurchaseVerification}
      onPollPendingPurchaseConnection={pollPendingPurchaseConnection}
      onRefreshPurchases={refreshPurchases}
      onDisconnectPurchases={disconnectPurchases}
      onRetryFailure={retryPluginFailure}
      onOpenFailure={openPluginFailure}
      onRevealFailure={revealPluginFailure}
      onIgnoreFailure={ignorePluginFailure}
      onUnignoreFailure={unignorePluginFailure}
      onRetryIssueType={retryPluginIssueCategory}
      onIgnoreIssueType={ignorePluginIssueCategory}
      onAutoIgnoreIssueType={autoIgnorePluginIssueCategory}
      onActivateVersion={activatePluginVersion}
      onUninstallVersion={removePluginVersion}
    />
  {/if}

  <StatusBar
    state={searchState}
    totalMatches={Math.max(displayedMatchCount, backendMatchCount)}
    filesWithMatches={groups.length}
    {nameOnly}
    {elapsedMs}
    {errorMessage}
    pluginStatus={pluginStatus}
    onManagePlugins={() => {
      pluginDialogSelection = null;
      pluginDialogPage = 'installed';
      pluginDialogOpen = true;
      void refreshPluginStatus();
    }}
  />
</main>

<style>
  :global(*) {
    box-sizing: border-box;
  }

  :global(:root) {
    font-family:
      Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    color: var(--text);
    background: var(--canvas);
    color-scheme: light;
    font-synthesis: none;
    text-rendering: optimizeLegibility;
    -webkit-font-smoothing: antialiased;
    --canvas: #eef1f4;
    --text: #1e252d;
    --muted: #66717d;
    --surface: #f7f9fa;
    --panel: #ffffff;
    --input: #ffffff;
    --disabled: #edf0f3;
    --border: #d9dee5;
    --border-subtle: #e7ebef;
    --border-strong: #c5ccd5;
    --accent: #16834a;
    --accent-strong: #0b5f32;
    --accent-soft: #79bf94;
    --accent-wash: #e7f5ec;
    --focus: rgba(22, 131, 74, 0.18);
    --selection: #f1f6f3;
    --selection-strong: #e2eee7;
    --preview-bg: #eaf0ee;
    --code-bg: #fbfcfb;
    --highlight: rgba(229, 174, 56, 0.36);
    --highlight-strong: rgba(220, 143, 26, 0.54);
    --highlight-row: rgba(229, 174, 56, 0.18);
    --highlight-row-soft: rgba(229, 174, 56, 0.08);
    --ok: var(--accent);
    --danger: #ba3c32;
    --accent-fill: #16834a;
    --accent-fill-hover: #0b5f32;
    --on-accent: #fff;
    --warning: #8d5a00;
    --warning-surface: #fff6e6;
    --warning-border: #e8d2a8;
    --match-text: #241800;
    --match-outline: #b06b00;
    --info: #485777;
    --info-surface: #f3f5fb;
    --info-border: #d5dae9;
    --purple: #69439b;
    --purple-surface: #f6f0ff;
    --purple-border: #dbc8f2;
    --overlay: rgb(30 37 45 / 26%);
  }

  :global(:root[data-theme='dark']) {
    color-scheme: dark;
    --canvas: #15191d;
    --text: #e5eaef;
    --muted: #aab5bf;
    --surface: #1d2329;
    --panel: #222930;
    --input: #191f24;
    --disabled: #2a323a;
    --border: #3a454f;
    --border-subtle: #303941;
    --border-strong: #54616d;
    --accent: #73ce9d;
    --accent-strong: #9de5b9;
    --accent-soft: #64a580;
    --accent-wash: #263e33;
    --focus: rgb(115 206 157 / 32%);
    --selection: #26362f;
    --selection-strong: #30493c;
    --preview-bg: #171d22;
    --code-bg: #1b2228;
    --highlight: rgb(208 148 48 / 36%);
    --highlight-strong: rgb(217 151 43 / 50%);
    --highlight-row: rgb(208 148 48 / 17%);
    --highlight-row-soft: rgb(208 148 48 / 9%);
    --danger: #ff9e94;
    --accent-fill: #237d4e;
    --accent-fill-hover: #19633e;
    --warning: #ffce7b;
    --warning-surface: #3a2e20;
    --warning-border: #715737;
    --match-text: #fff0cc;
    --match-outline: #e6ad58;
    --info: #bacdff;
    --info-surface: #282f49;
    --info-border: #4b5780;
    --purple: #d7b7ff;
    --purple-surface: #382b49;
    --purple-border: #5e4a77;
    --overlay: rgb(0 0 0 / 55%);
  }

  :global(body) {
    margin: 0;
    min-height: 100vh;
    overflow: hidden;
    color: var(--text);
    background: var(--canvas);
  }

  :global(button),
  :global(input) {
    font-family: inherit;
  }

  .app-shell {
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr) auto;
    width: 100vw;
    height: 100vh;
    background: var(--surface);
  }

  .app-shell.full-layout {
    grid-template-rows: auto auto minmax(0, 1fr) auto;
  }

  .app-shell.has-update,
  .app-shell.full-layout.has-update {
    grid-template-rows: auto auto auto minmax(0, 1fr) auto;
  }

  .results-toolbar {
    display: none;
  }

  .scope-summary {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px;
    align-items: end;
    min-height: 30px;
    border-bottom: 1px solid var(--border);
    padding: 6px 12px;
    color: var(--muted);
    background: var(--panel);
    font-size: 12px;
    font-weight: 650;
  }

  .update-cta {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    border-bottom: 1px solid var(--accent-soft);
    padding: 8px 12px;
    background: var(--accent-wash);
    color: var(--text);
    font-size: 12px;
  }

  .update-copy {
    display: flex;
    min-width: 0;
    flex-wrap: wrap;
    gap: 5px 8px;
    align-items: center;
  }

  .update-copy strong {
    color: var(--accent-strong);
  }

  .update-copy span {
    color: var(--muted);
    font-weight: 650;
  }

  .update-actions {
    display: flex;
    gap: 6px;
    align-items: center;
    justify-content: flex-end;
  }

  .update-actions button {
    height: 30px;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0 9px;
    font: inherit;
    font-size: 12px;
    font-weight: 800;
    cursor: pointer;
  }

  .update-primary {
    border-color: var(--accent-fill) !important;
    color: var(--on-accent);
    background: var(--accent-fill);
  }

  .update-primary:hover,
  .update-primary:focus-visible {
    background: var(--accent-fill-hover);
    outline: none;
  }

  .update-secondary,
  .update-dismiss {
    color: var(--accent-strong);
    background: var(--panel);
  }

  .update-secondary:hover,
  .update-secondary:focus-visible,
  .update-dismiss:hover,
  .update-dismiss:focus-visible {
    border-color: var(--accent-soft);
    background: var(--accent-wash);
    outline: none;
  }

  .update-dismiss {
    width: 30px;
    padding: 0;
  }

  .scope-path {
    min-width: 0;
  }

  .scope-summary :global(.path-control) {
    gap: 3px;
  }

  .scope-summary :global(.breadcrumbs) {
    display: none;
  }

  .mode-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    justify-content: flex-end;
  }

  .mode-pills button {
    height: 32px;
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    padding: 0 10px;
    color: var(--muted);
    background: var(--surface);
    font: inherit;
    font-size: 12px;
    font-weight: 800;
  }

  .mode-pills button.active {
    border-color: var(--accent-soft);
    color: var(--accent-strong);
    background: var(--accent-wash);
  }

  .workspace {
    display: grid;
    min-height: 0;
  }

  .workspace.layout-split > :global(.scope-panel),
  .workspace.layout-focus > :global(.scope-panel),
  .workspace.layout-focus > .panel-resizer {
    display: none;
  }

  .workspace.layout-focus {
    grid-template-columns: minmax(0, 1fr) !important;
    grid-template-rows: minmax(0, 1fr);
  }

  .workspace.layout-focus > :global(.results-panel),
  .workspace.layout-focus > :global(.preview-panel),
  .workspace.layout-focus > :global(.regex-panel) {
    grid-column: 1;
    grid-row: 1;
    min-height: 0;
  }

  .workspace.layout-focus > :global(.preview-panel),
  .workspace.layout-focus > :global(.regex-panel),
  .workspace.layout-focus.show-preview > :global(.results-panel) {
    display: none;
  }

  .workspace.layout-focus.show-preview > :global(.preview-panel),
  .workspace.layout-focus.show-preview > :global(.regex-panel) {
    display: grid;
  }

  .workspace.resizing {
    cursor: col-resize;
    user-select: none;
  }

  .workspace.resizing :global(*) {
    user-select: none;
  }

  .panel-resizer {
    width: 8px;
    min-width: 8px;
    height: 100%;
    border: 0;
    border-left: 1px solid var(--border);
    border-right: 1px solid var(--border);
    border-radius: 0;
    padding: 0;
    background: var(--preview-bg);
    cursor: col-resize;
  }

  .panel-resizer:hover,
  .panel-resizer:focus-visible {
    background: var(--accent-wash);
    outline: none;
  }

  .drawer-layer {
    position: fixed;
    inset: 0;
    z-index: 20;
  }

  .modal-layer {
    position: fixed;
    inset: 0;
    width: 100vw;
    max-width: 100vw;
    z-index: 35;
    display: grid;
    align-items: center;
    justify-items: center;
    padding: 18px;
    overflow: auto;
  }

  .drawer-backdrop,
  .modal-backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    padding: 0;
    background: var(--overlay);
  }

  .save-dialog {
    position: relative;
    z-index: 1;
    width: min(340px, 100%);
    max-width: calc(100vw - 24px);
    margin-inline: auto;
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
    background: var(--panel);
    box-shadow: 0 18px 42px rgba(30, 37, 45, 0.22);
  }

  .save-dialog form {
    display: grid;
    grid-template-rows: auto auto auto;
  }

  .save-dialog header,
  .save-dialog footer {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px;
    padding: 12px 14px 8px;
    background: var(--panel);
  }

  .save-dialog footer {
    justify-content: flex-end;
    gap: 8px;
    padding: 4px 14px 14px;
  }

  .save-dialog h2 {
    margin: 0;
    font-size: 15px;
    line-height: 1.3;
  }

  .save-body {
    display: grid;
    gap: 14px;
    padding: 8px 14px 12px;
  }

  .save-body .field {
    display: grid;
    gap: 5px;
  }

  .save-body label,
  .save-body .check-row span {
    color: var(--muted);
    font-size: 12px;
    font-weight: 700;
  }

  .save-body .field > label {
    color: var(--text);
  }

  .save-body input[type='text'],
  .save-body input:not([type]) {
    width: 100%;
    height: 34px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    padding: 0 9px;
    color: var(--text);
    background: var(--input);
    font: inherit;
    font-size: 12px;
  }

  .save-body input:focus {
    border-color: var(--accent-fill);
    box-shadow: 0 0 0 3px var(--focus);
    outline: none;
  }

  .save-body .check-row {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 9px;
    align-items: center;
  }

  .save-body .remember-group {
    display: grid;
    gap: 10px;
  }

  .save-body .remember-group p {
    margin: 0 0 2px;
    color: var(--text);
    font-size: 12px;
    font-weight: 750;
  }

  .save-body .remember-group input[type='checkbox'] {
    margin: 0;
  }

  .save-dialog button {
    height: 30px;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0 9px;
    color: var(--text);
    background: var(--input);
    font: inherit;
    font-size: 12px;
    font-weight: 750;
    cursor: pointer;
  }

  .save-dialog .primary-save {
    border-color: var(--accent-fill);
    color: var(--on-accent);
    background: var(--accent-fill);
  }

  .filters-drawer {
    position: relative;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    width: min(360px, calc(100vw - 32px));
    height: 100%;
    border-right: 1px solid var(--border);
    background: var(--panel);
    box-shadow: 0 14px 36px rgba(30, 37, 45, 0.22);
  }

  .drawer-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 44px;
    border-bottom: 1px solid var(--border);
    padding: 0 12px;
    background: var(--surface);
  }

  .drawer-header h2 {
    margin: 0;
    font-size: 14px;
  }

  .results-toolbar button,
  .drawer-header button {
    height: 28px;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0 9px;
    color: var(--text);
    background: var(--input);
    font: inherit;
    font-size: 12px;
    font-weight: 750;
  }

  .results-toolbar button:not(:disabled),
  .drawer-header button:not(:disabled) {
    cursor: pointer;
  }

  .results-toolbar button:disabled {
    color: var(--muted);
    background: var(--disabled);
  }

  @media (max-width: 1199px) {
    .scope-summary {
      min-height: 30px;
    }
  }

  @media (max-width: 849px) {
    .workspace {
      grid-template-columns: minmax(0, 1fr) !important;
      grid-template-rows: minmax(0, 1fr);
    }

    .workspace > :global(.scope-panel) {
      display: none;
    }

    .workspace > :global(.results-panel),
    .workspace > :global(.preview-panel),
    .workspace > :global(.regex-panel) {
      grid-column: 1;
      grid-row: 1;
      min-height: 0;
    }

    .workspace > :global(.preview-panel),
    .workspace > :global(.regex-panel),
    .workspace.show-preview > :global(.results-panel),
    .panel-resizer {
      display: none;
    }

    .workspace.show-preview > :global(.preview-panel),
    .workspace.show-preview > :global(.regex-panel) {
      display: grid;
    }
  }

  @media (max-width: 640px) {
    .scope-summary {
      grid-template-columns: minmax(0, 1fr) auto;
    }

    .update-cta {
      grid-template-columns: minmax(0, 1fr);
      gap: 8px;
    }

    .update-actions {
      justify-content: flex-start;
    }
  }

  @media (max-width: 599px) {
    .app-shell {
      grid-template-rows: auto auto minmax(0, 1fr) auto;
    }

    .app-shell.full-layout {
      grid-template-rows: auto minmax(0, 1fr) auto;
    }

    .app-shell.has-update {
      grid-template-rows: auto auto auto minmax(0, 1fr) auto;
    }

    .app-shell.full-layout.has-update {
      grid-template-rows: auto auto auto minmax(0, 1fr) auto;
    }

    .scope-summary {
      grid-template-columns: minmax(0, 1fr);
      min-height: 28px;
      padding: 6px 8px;
    }

    .mode-pills {
      justify-content: flex-start;
    }

    .results-toolbar {
      display: none;
    }
  }
</style>
