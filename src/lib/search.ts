import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type {
  FilePreview,
  CliLaunchRequest,
  InstallPluginResult,
  PluginIndexSummary,
  PluginIssue,
  PluginIssueCount,
  SearchBufferUpdatedEvent,
  SearchMatch,
  SearchRequest,
  SearchStatus,
  SearchStatusChangedEvent
} from './types';

export async function takeCliLaunch(): Promise<CliLaunchRequest | null> {
  return invoke<CliLaunchRequest | null>('take_cli_launch');
}

export async function searchFiles(request: SearchRequest): Promise<SearchMatch[]> {
  return invoke<SearchMatch[]>('search_files', { request });
}

export async function readFilePreview(
  path: string,
  startLine: number,
  endLine: number,
  encoding: string
): Promise<FilePreview> {
  return invoke<FilePreview>('read_file_preview', { path, startLine, endLine, encoding });
}

export type OpenFileRequest = {
  path: string;
  line?: number;
  column?: number;
  command?: string;
  arguments?: string[];
};

export async function openFilePath(request: OpenFileRequest): Promise<void> {
  return invoke<void>('open_file_path', { request });
}

export async function validateFileOpenerCommand(command: string): Promise<void> {
  return invoke<void>('validate_file_opener_command', { command });
}

export async function revealFilePath(path: string): Promise<void> {
  return invoke<void>('reveal_file_path', { path });
}

export async function copyTextNative(text: string): Promise<void> {
  return invoke<void>('copy_text', { text });
}

export async function homeDir(): Promise<string> {
  return invoke<string>('home_dir');
}

export async function listDirectory(path: string, includeHidden = false): Promise<string[]> {
  return invoke<string[]>('list_directory', { path, includeHidden });
}

export async function listenSearchBufferUpdated(onEvent: (event: SearchBufferUpdatedEvent) => void): Promise<() => void> {
  return listen<SearchBufferUpdatedEvent>('search_buffer_updated', (event) => onEvent(event.payload));
}

export async function listenSearchStatusChanged(onEvent: (event: SearchStatusChangedEvent) => void): Promise<() => void> {
  return listen<SearchStatusChangedEvent>('search_status_changed', (event) => onEvent(event.payload));
}

export async function startSearch(
  request: SearchRequest
): Promise<{ searchId: number; encoding: SearchRequest['encoding'] }> {
  return invoke('start_search', { request });
}

export async function getSearchStatus(searchId: number): Promise<SearchStatus> {
  return invoke<SearchStatus>('get_search_status', { searchId });
}

export async function getResults(searchId: number, offset: number, limit: number): Promise<SearchMatch[]> {
  return invoke<SearchMatch[]>('get_results', { searchId, offset, limit });
}

export async function cancelSearch(searchId: number): Promise<void> {
  return invoke<void>('cancel_search', { searchId });
}

export async function clearSearch(searchId: number): Promise<void> {
  return invoke<void>('clear_search', { searchId });
}

export async function getPluginIndexSummary(): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('get_plugin_index_summary');
}

export async function getPluginIssueCounts(pluginId: string): Promise<PluginIssueCount[]> {
  return invoke<PluginIssueCount[]>('get_plugin_issue_counts', { pluginId });
}

export async function getPluginIssues(
  pluginId: string,
  status?: string | null,
  errorCode?: string | null,
  limit = 25
): Promise<PluginIssue[]> {
  return invoke<PluginIssue[]>('get_plugin_issues', { pluginId, status, errorCode, limit });
}

export async function setPluginIndexPaused(paused: boolean): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('set_plugin_index_paused', { paused });
}

export async function rebuildPluginIndex(): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('rebuild_plugin_index');
}

export async function refreshPluginSupportedFiles(pluginId: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('refresh_plugin_supported_files', { pluginId });
}

export async function pluginFolderPath(): Promise<string> {
  return invoke<string>('plugin_folder_path');
}

export async function installPluginPackage(archivePath: string): Promise<InstallPluginResult> {
  return invoke<InstallPluginResult>('install_plugin_package', { archivePath });
}

export async function queuePluginScan(path: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('queue_plugin_scan', { path });
}

export async function resetPluginCache(pluginId: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('reset_plugin_cache', { pluginId });
}

export async function ignorePluginIssue(path: string, pluginId: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('ignore_plugin_issue', { path, pluginId });
}

export async function unignorePluginIssue(path: string, pluginId: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('unignore_plugin_issue', { path, pluginId });
}

export async function retryPluginIssueType(pluginId: string, errorCode: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('retry_plugin_issue_type', { pluginId, errorCode });
}

export async function ignorePluginIssueType(pluginId: string, errorCode: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('ignore_plugin_issue_type', { pluginId, errorCode });
}

export async function setPluginIssueTypeAutoIgnore(
  pluginId: string,
  errorCode: string,
  enabled: boolean
): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('set_plugin_issue_type_auto_ignore', { pluginId, errorCode, enabled });
}

export async function setActivePluginVersion(pluginId: string, version: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('set_active_plugin_version', { pluginId, version });
}

export async function setPluginEnabled(pluginId: string, enabled: boolean): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('set_plugin_enabled', { pluginId, enabled });
}

export async function uninstallPluginVersion(pluginId: string, version: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('uninstall_plugin_version', { pluginId, version });
}

export async function refreshPurchaseEntitlements(): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('refresh_purchase_entitlements');
}

export async function startPurchaseEmailVerification(email: string): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('start_purchase_email_verification', { email });
}

export async function pollPurchaseConnection(): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('poll_purchase_connection');
}

export async function disconnectPurchaseConnection(): Promise<PluginIndexSummary> {
  return invoke<PluginIndexSummary>('disconnect_purchase_connection');
}

export async function installPurchasedPlugin(pluginId: string): Promise<InstallPluginResult> {
  return invoke<InstallPluginResult>('install_purchased_plugin', { pluginId });
}
