pub mod app_auth;
pub mod cli;
mod network_settings;
pub mod plugins;
pub mod search;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf, MAIN_SEPARATOR};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use plugins::{
    classifier::meta_for_sm_text,
    indexer,
    meta::{SmMeta, SmRangeType},
    registry::PluginRegistry,
    runtime::PluginIndexRuntime,
};
use search::{
    names::{is_name_only, search_names},
    ripgrep::RipgrepSidecarProvider,
    runner::{run_rg_child, SearchRunOptions},
    FilePreview, FilePreviewLine, FilePreviewPageBreak, SearchMatch, SearchProvider, SearchRequest,
    SearchState, SearchStatus,
};
use serde::{Deserialize, Serialize};
use tauri::{
    menu::{MenuBuilder, SubmenuBuilder},
    Emitter, Manager, State,
};
use tauri_plugin_opener::OpenerExt;

const UI_RESULT_LIMIT: usize = 100_000;
const PREVIEW_MAX_SCAN_LINES: u64 = 250_000;
const DIRECTORY_SUGGESTION_LIMIT: usize = 500;
const IMPROVE_MENU_ID: &str = "improve-searchmonkey";
const FILE_OPENING_SETTINGS_MENU_ID: &str = "file-opening-settings";
const ABOUT_SEARCHMONKEY_MENU_ID: &str = "about-searchmonkey-iii";
const REGEX_CHEAT_SHEET_MENU_ID: &str = "regex-cheat-sheet";
const RELEASE_NOTES_MENU_ID: &str = "release-notes";
const WEBSITE_MENU_ID: &str = "searchmonkey-website";
const REPORT_ISSUE_MENU_ID: &str = "report-issue";
const CHECK_FOR_UPDATES_MENU_ID: &str = "check-for-updates";
const BROWSE_PLUGINS_MENU_ID: &str = "browse-plugins";
const MANAGE_PLUGINS_MENU_ID: &str = "manage-plugins";
const INSTALL_PLUGIN_MENU_ID: &str = "install-plugin";
const PAUSE_BACKGROUND_INDEXING_MENU_ID: &str = "pause-background-indexing";
const REBUILD_PLUGIN_CACHE_MENU_ID: &str = "rebuild-plugin-cache";
const OPEN_PLUGIN_FOLDER_MENU_ID: &str = "open-plugin-folder";
const PLUGIN_MENU_ITEM_PREFIX: &str = "plugin-entry:";
const PLUGINS_URL: &str = "https://searchmonkey.dev/plugins";

#[derive(Debug, Clone, Serialize)]
struct InstallPluginResult {
    plugin_id: String,
    version: String,
    status: plugins::runtime::PluginIndexSummary,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenFileRequest {
    path: String,
    line: Option<u64>,
    column: Option<u64>,
    command: Option<String>,
    arguments: Option<Vec<String>>,
}

struct InitialCliLaunch(Mutex<Option<cli::CliLaunchRequest>>);

#[tauri::command]
fn take_cli_launch(state: State<'_, InitialCliLaunch>) -> Option<cli::CliLaunchRequest> {
    state.0.lock().ok()?.take()
}

#[derive(Default)]
struct SearchSessions {
    next_id: AtomicU64,
    sessions: Mutex<std::collections::HashMap<u64, Arc<SearchSession>>>,
}

struct SearchSession {
    status: Mutex<SearchStatus>,
    results: Mutex<Vec<SearchMatch>>,
    child_pid: Mutex<Option<u32>>,
}

impl SearchSession {
    fn new(search_id: u64) -> Self {
        Self {
            status: Mutex::new(SearchStatus {
                search_id,
                state: SearchState::Starting,
                total_matches: 0,
                error_message: None,
            }),
            results: Mutex::new(Vec::new()),
            child_pid: Mutex::new(None),
        }
    }
}

#[tauri::command]
async fn search_files(
    app: tauri::AppHandle,
    request: SearchRequest,
    plugin_index: State<'_, PluginIndexRuntime>,
) -> Result<Vec<SearchMatch>, String> {
    if is_name_only(&request) {
        return tauri::async_runtime::spawn_blocking(move || {
            let mut results = Vec::new();
            let limit = request.max_matches.unwrap_or(UI_RESULT_LIMIT).max(1);
            search_names(&request, limit, || false, |result| results.push(result))
                .map_err(|err| err.to_string())?;
            Ok(results)
        })
        .await
        .map_err(|err| err.to_string())?;
    }
    queue_plugin_scan_for_path(&plugin_index, &request.path);
    let provider = RipgrepSidecarProvider::new(app);
    plugin_index.search_started();

    let result = provider
        .search(request)
        .await
        .map_err(|err| err.to_string());
    plugin_index.search_finished();
    result.map(|results| {
        prioritize_outdated_search_results(&plugin_index, &results);
        results
    })
}

#[tauri::command]
async fn read_file_preview(
    path: String,
    start_line: u64,
    end_line: u64,
    encoding: String,
) -> Result<FilePreview, String> {
    if start_line == 0 || end_line == 0 || start_line > end_line {
        return Err("Preview line range is invalid.".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        read_file_preview_range(path, start_line, end_line, encoding)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn read_file_preview_range(
    path: String,
    start_line: u64,
    end_line: u64,
    encoding: String,
) -> Result<FilePreview, String> {
    let file = std::fs::File::open(&path).map_err(|err| err.to_string())?;
    let mut reader = BufReader::new(file);
    let preview_meta = load_preview_meta(Path::new(&path));
    let mut lines = Vec::new();
    let mut saw_after_window = false;
    let mut buffer = Vec::new();
    let mut offset = 0u64;
    let mut number = 0u64;

    loop {
        buffer.clear();
        let bytes_read = reader
            .read_until(b'\n', &mut buffer)
            .map_err(|err| err.to_string())?;
        if bytes_read == 0 {
            break;
        }

        number += 1;
        let line_start = offset;
        offset += bytes_read as u64;

        if number > PREVIEW_MAX_SCAN_LINES {
            return Err(
                "Preview skipped because the match is too deep in a large file.".to_string(),
            );
        }

        if number < start_line {
            continue;
        }

        if number > end_line {
            saw_after_window = true;
            break;
        }

        let trimmed = trim_line_ending(&buffer);
        let text = decode_preview_line(trimmed, &encoding, preview_meta.is_some());

        lines.push(FilePreviewLine {
            number,
            text,
            is_match: false,
            match_ranges: Vec::new(),
            page_breaks: preview_meta
                .as_ref()
                .map(|meta| page_breaks_for_line(meta, line_start, trimmed.len() as u64))
                .unwrap_or_default(),
        });
    }

    let actual_end_line = lines.last().map(|line| line.number).unwrap_or(start_line);

    Ok(FilePreview {
        path,
        start_line,
        end_line: actual_end_line,
        lines,
        truncated: start_line > 1 || saw_after_window,
    })
}

fn decode_preview_line(bytes: &[u8], encoding: &str, is_plugin_preview: bool) -> String {
    if encoding == "windows-1250" && !is_plugin_preview {
        let (text, _, _) = encoding_rs::WINDOWS_1250.decode(bytes);
        text.into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod preview_encoding_tests {
    use super::decode_preview_line;

    #[test]
    fn decodes_windows_1250_preview_text() {
        assert_eq!(
            decode_preview_line(b"Probl\xe9my", "windows-1250", false),
            "Problémy"
        );
    }

    #[test]
    fn keeps_generated_plugin_previews_as_utf8() {
        assert_eq!(
            decode_preview_line("Problémy".as_bytes(), "windows-1250", true),
            "Problémy"
        );
    }
}

fn trim_line_ending(bytes: &[u8]) -> &[u8] {
    if bytes.ends_with(b"\r\n") {
        &bytes[..bytes.len() - 2]
    } else if bytes.ends_with(b"\n") {
        &bytes[..bytes.len() - 1]
    } else {
        bytes
    }
}

fn load_preview_meta(path: &Path) -> Option<SmMeta> {
    let meta_path = meta_for_sm_text(path)?;
    SmMeta::load(meta_path).ok()
}

fn page_breaks_for_line(
    meta: &SmMeta,
    line_start: u64,
    line_length: u64,
) -> Vec<FilePreviewPageBreak> {
    let line_end = line_start + line_length;
    let mut page_breaks = meta
        .ranges
        .iter()
        .filter(|range| range.kind == SmRangeType::PageBreak)
        .filter(|range| line_start <= range.start && range.start < line_end)
        .map(|range| FilePreviewPageBreak {
            page: range.page,
            label: range.label.clone(),
        })
        .collect::<Vec<_>>();
    page_breaks.sort_by_key(|page_break| page_break.page.unwrap_or(0));
    page_breaks
}

#[tauri::command]
fn home_dir() -> Result<String, String> {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map_err(|_| "Could not resolve the current user's home directory".to_string())
}

#[tauri::command]
async fn list_directory(path: String, include_hidden: bool) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || list_directory_entries(path, include_hidden))
        .await
        .map_err(|err| err.to_string())?
}

fn list_directory_entries(path: String, include_hidden: bool) -> Result<Vec<String>, String> {
    let path = expand_home_path(&path)?;
    if path.as_os_str().is_empty() {
        return Ok(list_windows_drive_roots()
            .into_iter()
            .take(DIRECTORY_SUGGESTION_LIMIT)
            .collect());
    }
    let entries = std::fs::read_dir(path).map_err(|err| err.to_string())?;
    let mut suggestions = Vec::new();

    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };

        let name = entry.file_name().to_string_lossy().to_string();

        if name.is_empty() {
            continue;
        }

        if !include_hidden && name.starts_with('.') {
            continue;
        }

        if entry.path().is_dir() {
            suggestions.push(name);
        }
    }

    suggestions.sort_by_key(|name| name.to_lowercase());

    Ok(suggestions
        .into_iter()
        .take(DIRECTORY_SUGGESTION_LIMIT)
        .map(|name| format!("{name}{MAIN_SEPARATOR}"))
        .collect())
}

#[cfg(windows)]
fn list_windows_drive_roots() -> Vec<String> {
    ('A'..='Z')
        .filter_map(|drive| {
            let root = format!("{drive}:\\");
            Path::new(&root).is_dir().then_some(root)
        })
        .collect()
}

#[cfg(not(windows))]
fn list_windows_drive_roots() -> Vec<String> {
    Vec::new()
}

fn expand_home_path(path: &str) -> Result<PathBuf, String> {
    if path == "~" {
        return home_dir().map(PathBuf::from);
    }

    if let Some(rest) = path.strip_prefix("~/") {
        return home_dir().map(|home| Path::new(&home).join(rest));
    }

    Ok(PathBuf::from(path))
}

#[tauri::command]
async fn open_file_path(request: OpenFileRequest) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_path(request))
        .await
        .map_err(|err| err.to_string())?
}

fn open_path(request: OpenFileRequest) -> Result<(), String> {
    let path = existing_path(request.path)?;
    if path.is_dir() {
        return open_path_native(path.to_string_lossy().to_string());
    }
    let Some(command) = request
        .command
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return open_path_native(path.to_string_lossy().to_string());
    };

    let path_value = path.to_string_lossy();
    let line = request.line.unwrap_or(1).max(1).to_string();
    let column = request.column.unwrap_or(1).max(1).to_string();
    let arguments = request
        .arguments
        .unwrap_or_else(|| vec!["{path}".to_string()]);
    if !arguments.iter().any(|argument| argument.contains("{path}")) {
        return Err("Custom opener arguments must include {path}.".to_string());
    }
    let arguments = arguments.into_iter().map(|argument| {
        argument
            .replace("{path}", &path_value)
            .replace("{line}", &line)
            .replace("{column}", &column)
    });

    let executable = resolve_file_opener_command(&command)?;
    Command::new(executable)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not launch custom file opener: {err}"))
}

#[tauri::command]
fn validate_file_opener_command(command: String) -> Result<(), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("Enter an application or executable.".to_string());
    }

    resolve_file_opener_command(command).map(|_| ())
}

fn resolve_file_opener_command(command: &str) -> Result<PathBuf, String> {
    let path = expand_home_path(command)?;
    #[cfg(target_os = "macos")]
    if path.is_dir()
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
    {
        return macos_app_executable(&path);
    }

    if path.is_absolute() || path.components().count() > 1 {
        return path
            .is_file()
            .then_some(path.clone())
            .ok_or_else(|| format!("Executable does not exist: {}", path.display()));
    }

    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .flat_map(|directory| executable_candidates(&directory, command))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| format!("Executable was not found in PATH: {command}"))
}

#[cfg(target_os = "macos")]
fn macos_app_executable(app_path: &Path) -> Result<PathBuf, String> {
    let info_plist = app_path.join("Contents").join("Info.plist");
    let output = Command::new("plutil")
        .args(["-extract", "CFBundleExecutable", "raw", "-o", "-"])
        .arg(&info_plist)
        .output()
        .map_err(|err| format!("Could not inspect application bundle: {err}"))?;

    if !output.status.success() {
        return Err(format!(
            "Application bundle has no readable executable: {}",
            app_path.display()
        ));
    }

    let executable_name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let executable = app_path
        .join("Contents")
        .join("MacOS")
        .join(executable_name);
    executable.is_file().then_some(executable).ok_or_else(|| {
        format!(
            "Application bundle executable does not exist: {}",
            app_path.display()
        )
    })
}

fn executable_candidates(directory: &Path, command: &str) -> Vec<PathBuf> {
    let candidate = directory.join(command);
    #[cfg(windows)]
    {
        if Path::new(command).extension().is_some() {
            return vec![candidate];
        }
        let extensions =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        return extensions
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(|extension| directory.join(format!("{command}{extension}")))
            .collect();
    }
    #[cfg(not(windows))]
    vec![candidate]
}

#[tauri::command]
async fn index_file_with_plugin(source_path: String) -> Result<indexer::IndexResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let source_path = expand_home_path(source_path.trim())?;
        indexer::index_file_with_plugin(&source_path).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
fn get_plugin_index_summary(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn get_plugin_index_status(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn get_plugin_issue_counts(
    plugin_index: State<'_, PluginIndexRuntime>,
    plugin_id: String,
) -> Result<Vec<plugins::runtime::PluginIssueCount>, String> {
    plugin_index
        .issue_counts(plugin_id.trim())
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn get_plugin_issues(
    plugin_index: State<'_, PluginIndexRuntime>,
    plugin_id: String,
    status: Option<String>,
    error_code: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<plugins::runtime::PluginIssue>, String> {
    plugin_index
        .issues_page(
            plugin_id.trim(),
            status.as_deref(),
            error_code.as_deref(),
            limit.unwrap_or(25),
        )
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn queue_plugin_scan(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    path: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    let path = expand_home_path(path.trim())?;
    if path.exists() {
        if path.is_file() {
            plugin_index
                .request_retry(&path)
                .map_err(|err| err.to_string())?;
        } else {
            plugin_index
                .request_user_scan(&path)
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn ignore_plugin_issue(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    path: String,
    plugin_id: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    let path = expand_home_path(path.trim())?;
    plugin_index
        .ignore_issue(&path, plugin_id.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn unignore_plugin_issue(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    path: String,
    plugin_id: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    let path = expand_home_path(path.trim())?;
    plugin_index
        .unignore_issue(&path, plugin_id.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn retry_plugin_issue_type(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
    error_code: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .retry_issue_type(plugin_id.trim(), error_code.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn ignore_plugin_issue_type(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
    error_code: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .ignore_issue_type(plugin_id.trim(), error_code.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_plugin_issue_type_auto_ignore(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
    error_code: String,
    enabled: bool,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .set_issue_type_auto_ignore(plugin_id.trim(), error_code.trim(), enabled)
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_plugin_index_paused(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    paused: bool,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    let _ = plugin_index.set_paused(paused);
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn rebuild_plugin_index(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    let _ = plugin_index.rebuild();
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn refresh_plugin_supported_files(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .refresh_plugin_supported_files(plugin_id.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn reset_plugin_cache(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .reset_plugin_cache(plugin_id.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn plugin_folder_path(plugin_index: State<'_, PluginIndexRuntime>) -> Result<String, String> {
    plugin_index
        .default_plugin_folder()
        .map(|path| path.display().to_string())
        .ok_or_else(|| "Could not resolve the plugin folder.".to_string())
}

#[tauri::command]
fn install_plugin_package(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    archive_path: String,
) -> Result<InstallPluginResult, String> {
    let archive_path = expand_home_path(archive_path.trim())?;
    let (plugin_id, version, _status) = plugin_index
        .install_plugin_archive(&archive_path)
        .map_err(|err| err.to_string())?;
    Ok(InstallPluginResult {
        plugin_id,
        version,
        status: app_auth::decorate_plugin_summary(&plugin_index, &app_auth),
    })
}

#[tauri::command]
fn set_active_plugin_version(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
    version: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .set_active_plugin_version(plugin_id.trim(), version.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_plugin_enabled(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
    enabled: bool,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .set_plugin_enabled(plugin_id.trim(), enabled)
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn uninstall_plugin_version(
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
    version: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    plugin_index
        .uninstall_plugin_version(plugin_id.trim(), version.trim())
        .map(|_| app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn refresh_purchase_entitlements(
    app: tauri::AppHandle,
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    network_settings::require_plugin_marketplace(&app)?;
    app_auth
        .refresh_entitlements(&app)
        .inspect_err(|error| app_auth::reconcile_refresh_failure(&app_auth, error))
        .map_err(|err| err.to_string())?;
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn start_purchase_email_verification(
    app: tauri::AppHandle,
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    email: String,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    network_settings::require_plugin_marketplace(&app)?;
    app_auth
        .start_email_verification(&app, email.trim())
        .map_err(|err| err.to_string())?;
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn poll_purchase_connection(
    app: tauri::AppHandle,
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    network_settings::require_plugin_marketplace(&app)?;
    app_auth
        .poll_pending_request(&app)
        .inspect_err(|error| app_auth::reconcile_refresh_failure(&app_auth, error))
        .map_err(|err| err.to_string())?;
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn disconnect_purchase_connection(
    app: tauri::AppHandle,
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
) -> Result<plugins::runtime::PluginIndexSummary, String> {
    app_auth.disconnect(&app).map_err(|err| err.to_string())?;
    Ok(app_auth::decorate_plugin_summary(&plugin_index, &app_auth))
}

#[tauri::command]
fn install_purchased_plugin(
    app: tauri::AppHandle,
    plugin_index: State<'_, PluginIndexRuntime>,
    app_auth: State<'_, app_auth::AppAuthRuntime>,
    plugin_id: String,
) -> Result<InstallPluginResult, String> {
    network_settings::require_plugin_marketplace(&app)?;
    let (plugin_id, version, _status) = app_auth
        .install_marketplace_plugin(&app, &plugin_index, plugin_id.trim())
        .map_err(|err| err.to_string())?;
    Ok(InstallPluginResult {
        plugin_id,
        version,
        status: app_auth::decorate_plugin_summary(&plugin_index, &app_auth),
    })
}

#[tauri::command]
async fn reveal_file_path(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || reveal_path_native(path))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn copy_text(text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || copy_text_native(&text))
        .await
        .map_err(|err| err.to_string())?
}

fn existing_path(path: String) -> Result<PathBuf, String> {
    let path = expand_home_path(path.trim())?;

    if path.exists() {
        Ok(path)
    } else {
        Err(format!("Path does not exist: {}", path.display()))
    }
}

#[cfg(target_os = "macos")]
fn open_path_native(path: String) -> Result<(), String> {
    run_native_command(Command::new("open").arg(existing_path(path)?))
}

#[cfg(target_os = "macos")]
fn reveal_path_native(path: String) -> Result<(), String> {
    run_native_command(Command::new("open").arg("-R").arg(existing_path(path)?))
}

#[cfg(target_os = "windows")]
fn open_path_native(path: String) -> Result<(), String> {
    let path = existing_path(path)?.to_string_lossy().to_string();
    run_native_command(Command::new("cmd").args(["/C", "start", "", &path]))
}

#[cfg(target_os = "windows")]
fn reveal_path_native(path: String) -> Result<(), String> {
    let path = existing_path(path)?.to_string_lossy().to_string();
    run_native_command(Command::new("explorer").arg(format!("/select,{path}")))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_path_native(path: String) -> Result<(), String> {
    run_native_command(Command::new("xdg-open").arg(existing_path(path)?))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn reveal_path_native(path: String) -> Result<(), String> {
    let path = existing_path(path)?;
    let directory = if path.is_dir() {
        path
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "Could not resolve containing directory.".to_string())?
    };

    run_native_command(Command::new("xdg-open").arg(directory))
}

fn run_native_command(command: &mut Command) -> Result<(), String> {
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|err| err.to_string())?;

    if status.success() {
        Ok(())
    } else {
        Err(format!("Command failed with status {status}"))
    }
}

#[cfg(target_os = "macos")]
fn copy_text_native(text: &str) -> Result<(), String> {
    write_to_clipboard_command("pbcopy", &[], text)
}

#[cfg(target_os = "windows")]
fn copy_text_native(text: &str) -> Result<(), String> {
    write_to_clipboard_command("clip", &[], text)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn copy_text_native(text: &str) -> Result<(), String> {
    write_to_clipboard_command("wl-copy", &[], text)
        .or_else(|_| write_to_clipboard_command("xclip", &["-selection", "clipboard"], text))
        .or_else(|_| write_to_clipboard_command("xsel", &["--clipboard", "--input"], text))
}

fn write_to_clipboard_command(program: &str, args: &[&str], text: &str) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| err.to_string())?;

    child
        .stdin
        .as_mut()
        .ok_or_else(|| "Clipboard command stdin was unavailable.".to_string())?
        .write_all(text.as_bytes())
        .map_err(|err| err.to_string())?;

    let status = child.wait().map_err(|err| err.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Clipboard command failed with status {status}"))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartedSearch {
    search_id: u64,
    encoding: String,
}

#[tauri::command]
async fn start_search(
    app: tauri::AppHandle,
    request: SearchRequest,
    sessions: State<'_, SearchSessions>,
    plugin_index: State<'_, PluginIndexRuntime>,
) -> Result<StartedSearch, String> {
    let search_id = sessions.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    let session = Arc::new(SearchSession::new(search_id));
    let result_limit = request.max_matches.unwrap_or(UI_RESULT_LIMIT).max(1);
    if is_name_only(&request) {
        let encoding = request.encoding.clone();
        sessions
            .sessions
            .lock()
            .map_err(|_| "search session store is unavailable".to_string())?
            .insert(search_id, session.clone());
        set_search_state(&session, SearchState::Running, None);
        thread::spawn(move || {
            let result = search_names(
                &request,
                result_limit,
                || {
                    session
                        .status
                        .lock()
                        .is_ok_and(|status| status.state == SearchState::Cancelling)
                },
                |result| {
                    if let Ok(mut results) = session.results.lock() {
                        results.push(result);
                        if let Ok(mut status) = session.status.lock() {
                            status.total_matches = results.len();
                        }
                    }
                },
            );
            if let Ok(mut status) = session.status.lock() {
                if status.state == SearchState::Cancelling {
                    status.state = SearchState::Cancelled;
                } else if let Err(error) = result {
                    status.state = SearchState::Failed;
                    status.error_message = Some(format!("{error:#}"));
                } else {
                    status.state = SearchState::Completed;
                }
            }
        });
        return Ok(StartedSearch {
            search_id,
            encoding,
        });
    }

    queue_plugin_scan_for_path(&plugin_index, &request.path);
    let provider = RipgrepSidecarProvider::new(app.clone());
    let modified_after = request.modified_after;
    let result_path_filter = crate::search::ripgrep::ResultPathFilter::from_request(&request);
    if crate::search::debug_logging_enabled() {
        eprintln!(
            "searchmonkey search {search_id}: start path={} query_len={} regex={} case_sensitive={} hidden={} follow_symlinks={} multiline={} include_patterns={:?} exclude_patterns={:?} max_matches={:?}",
            request.path,
            request.query.len(),
            request.regex,
            request.case_sensitive,
            request.hidden,
            request.follow_symlinks,
            request.multiline,
            request.include_patterns,
            request.exclude_patterns,
            request.max_matches
        );
    }
    let (mut child, encoding) = provider.spawn(request).map_err(|err| err.to_string())?;
    let child_pid = child.id();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ripgrep stdout was not available".to_string())?;
    *session
        .child_pid
        .lock()
        .map_err(|_| "search process handle is unavailable".to_string())? = Some(child_pid);
    sessions
        .sessions
        .lock()
        .map_err(|_| "search session store is unavailable".to_string())?
        .insert(search_id, session.clone());

    set_search_state(&session, SearchState::Running, None);
    plugin_index.search_started();
    let plugin_index = plugin_index.inner().clone();

    thread::spawn(move || {
        let summary = run_rg_child(
            child,
            stdout,
            SearchRunOptions {
                search_id,
                result_limit,
                modified_after,
                plugin_registry: provider.plugin_registry(),
                result_path_filter,
            },
            |result, total_matches| {
                prioritize_outdated_search_result(&plugin_index, &result);
                if let Ok(mut results) = session.results.lock() {
                    results.push(result);
                }
                if let Ok(mut status) = session.status.lock() {
                    status.total_matches = total_matches;
                }
            },
        );

        if let Ok(mut status) = session.status.lock() {
            status.total_matches = summary.total_matches;
        }
        if crate::search::debug_logging_enabled() {
            eprintln!(
                "searchmonkey search {search_id}: summary raw_stdout_lines={} raw_match_lines={} remapped_or_plain_matches={} skipped_result_path_filter={} total_matches={} buffered_matches={} skipped_modified={} elapsed={:.2}s",
                summary.raw_stdout_lines,
                summary.raw_match_lines,
                summary.remapped_or_plain_matches,
                summary.skipped_result_path_filter,
                summary.total_matches,
                summary.buffered_matches,
                summary.skipped_modified,
                summary.elapsed_secs
            );
        }
        let current_state = session
            .status
            .lock()
            .ok()
            .map(|status| status.state.clone())
            .unwrap_or(SearchState::Failed);
        let final_state = if current_state == SearchState::Cancelling {
            SearchState::Cancelled
        } else {
            summary.final_state
        };
        set_search_state(&session, final_state, summary.error_message);
        if let Ok(mut session_child_pid) = session.child_pid.lock() {
            *session_child_pid = None;
        }
        plugin_index.search_finished();
    });

    Ok(StartedSearch {
        search_id,
        encoding,
    })
}

#[tauri::command]
fn get_search_status(
    sessions: State<'_, SearchSessions>,
    search_id: u64,
) -> Result<SearchStatus, String> {
    let session = find_session(&sessions, search_id)?;
    session
        .status
        .lock()
        .map(|status| status.clone())
        .map_err(|_| "search status is unavailable".to_string())
}

#[tauri::command]
fn get_results(
    sessions: State<'_, SearchSessions>,
    search_id: u64,
    offset: usize,
    limit: usize,
) -> Result<Vec<SearchMatch>, String> {
    let session = find_session(&sessions, search_id)?;
    let results = session
        .results
        .lock()
        .map_err(|_| "search results are unavailable".to_string())?;
    if offset >= results.len() {
        return Ok(Vec::new());
    }

    let end = offset.saturating_add(limit).min(results.len());
    Ok(results[offset..end].to_vec())
}

#[tauri::command]
fn cancel_search(sessions: State<'_, SearchSessions>, search_id: u64) -> Result<(), String> {
    let session = find_session(&sessions, search_id)?;
    if !mark_search_cancelling(&session) {
        return Ok(());
    }

    let child_pid = session
        .child_pid
        .lock()
        .map_err(|_| "search process handle is unavailable".to_string())?
        .to_owned();
    if let Some(child_pid) = child_pid {
        kill_search_process(child_pid).map_err(|err| err.to_string())?;
    }

    Ok(())
}

#[tauri::command]
fn clear_search(sessions: State<'_, SearchSessions>, search_id: u64) -> Result<(), String> {
    let session = sessions
        .sessions
        .lock()
        .map_err(|_| "search session store is unavailable".to_string())?
        .remove(&search_id);
    if let Some(session) = session.filter(|session| mark_search_cancelling(session)) {
        let child_pid = session
            .child_pid
            .lock()
            .map_err(|_| "search process handle is unavailable".to_string())?
            .to_owned();
        if let Some(child_pid) = child_pid {
            let _ = kill_search_process(child_pid);
        }
    }

    Ok(())
}

fn mark_search_cancelling(session: &SearchSession) -> bool {
    let Ok(mut status) = session.status.lock() else {
        return false;
    };
    if !matches!(status.state, SearchState::Starting | SearchState::Running) {
        return false;
    }
    status.state = SearchState::Cancelling;
    true
}

fn find_session(
    sessions: &State<'_, SearchSessions>,
    search_id: u64,
) -> Result<Arc<SearchSession>, String> {
    sessions
        .sessions
        .lock()
        .map_err(|_| "search session store is unavailable".to_string())?
        .get(&search_id)
        .cloned()
        .ok_or_else(|| "search session was not found".to_string())
}

fn set_search_state(session: &SearchSession, state: SearchState, error_message: Option<String>) {
    if let Ok(mut status) = session.status.lock() {
        status.state = state;
        status.error_message = error_message;
    }
}

fn kill_search_process(pid: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let pid = pid as i32;
        unsafe {
            if libc::kill(-pid, libc::SIGTERM) == 0 {
                return Ok(());
            }
        }

        unsafe {
            if libc::kill(pid, libc::SIGTERM) == 0 {
                return Ok(());
            }
        }

        return Err(std::io::Error::last_os_error());
    }

    #[cfg(windows)]
    {
        let status = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;

        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("taskkill failed with status {status}"),
            ))
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "cancel by process id is not supported on this platform",
        ))
    }
}

fn queue_plugin_scan_for_path(plugin_index: &PluginIndexRuntime, path: &str) {
    let Ok(path) = expand_home_path(path.trim()) else {
        return;
    };
    if should_skip_automatic_plugin_scan(&path) {
        return;
    }
    if path.exists() {
        let _ = plugin_index.request_scan(&path);
    }
}

fn should_skip_automatic_plugin_scan(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        if path == Path::new("/") || path == Path::new("/Users") {
            return true;
        }

        return home_dir()
            .map(|home| path == Path::new(&home))
            .unwrap_or(false);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

fn prioritize_outdated_search_results(plugin_index: &PluginIndexRuntime, results: &[SearchMatch]) {
    for result in results {
        prioritize_outdated_search_result(plugin_index, result);
    }
}

fn prioritize_outdated_search_result(plugin_index: &PluginIndexRuntime, result: &SearchMatch) {
    if result.meta_outdated != Some(true) {
        return;
    }

    let path = Path::new(&result.path);
    if !path.exists() {
        return;
    }

    let _ = plugin_index.request_retry(path);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let cwd = std::env::current_dir().unwrap_or_default();
    let initial_cli_launch = match cli::parse(std::env::args(), &cwd) {
        Ok(cli::CliAction::Launch(request)) => request,
        Ok(cli::CliAction::Print(message)) => {
            println!("{message}");
            return;
        }
        Err(message) => {
            eprintln!("searchmonkey: {message}\nTry 'searchmonkey --help' for more information.");
            std::process::exit(2);
        }
    };
    let plugin_discovery = PluginRegistry::discover_default().unwrap_or_default();
    let mut installed_plugin_labels = plugin_discovery
        .registry
        .by_id
        .values()
        .map(|plugin| {
            (
                format!("{PLUGIN_MENU_ITEM_PREFIX}{}", plugin.id),
                format!("{}…", plugin.name),
            )
        })
        .collect::<Vec<_>>();
    installed_plugin_labels.sort_by(|left, right| left.1.cmp(&right.1));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let cwd = Path::new(&cwd);
            match cli::parse(args, cwd) {
                Ok(cli::CliAction::Launch(Some(request))) => {
                    let _ = app.emit("cli-launch", request);
                }
                Err(message) => {
                    let _ = app.emit("cli-launch-error", message);
                }
                _ => {}
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .menu(move |app| {
            let app_menu = SubmenuBuilder::new(app, "Searchmonkey III")
                .text(ABOUT_SEARCHMONKEY_MENU_ID, "About Searchmonkey III")
                .separator()
                .text(FILE_OPENING_SETTINGS_MENU_ID, "Settings…")
                .separator()
                .quit()
                .build()?;
            let help_menu = SubmenuBuilder::new(app, "Help")
                .text(REGEX_CHEAT_SHEET_MENU_ID, "Regex Cheat Sheet")
                .separator()
                .text(CHECK_FOR_UPDATES_MENU_ID, "Check for Updates...")
                .separator()
                .text(RELEASE_NOTES_MENU_ID, "Release Notes")
                .text(WEBSITE_MENU_ID, "Searchmonkey Website")
                .text(REPORT_ISSUE_MENU_ID, "Report an Issue")
                .separator()
                .text(IMPROVE_MENU_ID, "Improve Searchmonkey")
                .build()?;
            let edit_menu = SubmenuBuilder::new(app, "Edit")
                .undo()
                .redo()
                .separator()
                .cut()
                .copy()
                .paste()
                .select_all()
                .build()?;
            let mut plugins_menu = SubmenuBuilder::new(app, "Plugins")
                .text(BROWSE_PLUGINS_MENU_ID, "Browse Plugins")
                .separator()
                .text(MANAGE_PLUGINS_MENU_ID, "Manage Plugins…")
                .text(INSTALL_PLUGIN_MENU_ID, "Install Plugin…")
                .separator();
            for (id, label) in &installed_plugin_labels {
                plugins_menu = plugins_menu.text(id, label);
            }
            let plugins_menu = plugins_menu
                .separator()
                .text(
                    PAUSE_BACKGROUND_INDEXING_MENU_ID,
                    "Pause Background Processing",
                )
                .text(REBUILD_PLUGIN_CACHE_MENU_ID, "Reset All Processing Cache")
                .text(OPEN_PLUGIN_FOLDER_MENU_ID, "Open Plugins Folder")
                .build()?;

            MenuBuilder::new(app)
                .item(&app_menu)
                .item(&edit_menu)
                .item(&plugins_menu)
                .item(&help_menu)
                .build()
        })
        .on_menu_event(|app, event| {
            if event.id() == IMPROVE_MENU_ID {
                let _ = app.emit("open-improve-searchmonkey", ());
            }

            if event.id() == FILE_OPENING_SETTINGS_MENU_ID {
                let _ = app.emit("open-file-opening-settings", ());
            }

            if event.id() == ABOUT_SEARCHMONKEY_MENU_ID {
                let _ = app.emit("open-about-searchmonkey", ());
            }

            if event.id() == REGEX_CHEAT_SHEET_MENU_ID {
                let _ = app.emit("open-regex-cheat-sheet", ());
            }

            if event.id() == RELEASE_NOTES_MENU_ID {
                let _ = app.emit("open-release-notes", ());
            }

            if event.id() == WEBSITE_MENU_ID {
                let _ = app.emit("open-searchmonkey-website", ());
            }

            if event.id() == REPORT_ISSUE_MENU_ID {
                let _ = app.emit("open-report-issue", ());
            }

            if event.id() == CHECK_FOR_UPDATES_MENU_ID {
                let _ = app.emit("check-for-updates", ());
            }

            if event.id() == BROWSE_PLUGINS_MENU_ID {
                let _ = app.opener().open_url(PLUGINS_URL, None::<&str>);
            }

            if event.id() == MANAGE_PLUGINS_MENU_ID {
                let _ = app.emit("open-manage-plugins", Option::<String>::None);
            }

            if event.id() == INSTALL_PLUGIN_MENU_ID {
                let _ = app.emit("open-install-plugin", ());
            }

            if event.id() == PAUSE_BACKGROUND_INDEXING_MENU_ID {
                let _ = app.emit("toggle-plugin-indexing", ());
            }

            if event.id() == REBUILD_PLUGIN_CACHE_MENU_ID {
                let _ = app.emit("rebuild-plugin-index", ());
            }

            if event.id() == OPEN_PLUGIN_FOLDER_MENU_ID {
                let _ = app.emit("open-plugin-folder", ());
            }

            if let Some(plugin_id) = event.id().0.strip_prefix(PLUGIN_MENU_ITEM_PREFIX) {
                let _ = app.emit("open-manage-plugins", Some(plugin_id.to_string()));
            }
        })
        .manage(SearchSessions::default())
        .manage(InitialCliLaunch(Mutex::new(initial_cli_launch)))
        .manage(PluginIndexRuntime::default())
        .manage(app_auth::AppAuthRuntime::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            cancel_search,
            clear_search,
            copy_text,
            disconnect_purchase_connection,
            network_settings::get_network_settings,
            network_settings::save_network_settings,
            get_plugin_index_summary,
            get_results,
            get_plugin_issue_counts,
            get_plugin_issues,
            get_plugin_index_status,
            get_search_status,
            home_dir,
            ignore_plugin_issue,
            ignore_plugin_issue_type,
            install_plugin_package,
            install_purchased_plugin,
            index_file_with_plugin,
            list_directory,
            open_file_path,
            poll_purchase_connection,
            plugin_folder_path,
            queue_plugin_scan,
            read_file_preview,
            rebuild_plugin_index,
            refresh_purchase_entitlements,
            refresh_plugin_supported_files,
            reveal_file_path,
            reset_plugin_cache,
            search_files,
            set_active_plugin_version,
            set_plugin_enabled,
            set_plugin_index_paused,
            set_plugin_issue_type_auto_ignore,
            start_purchase_email_verification,
            start_search,
            take_cli_launch,
            retry_plugin_issue_type,
            uninstall_plugin_version,
            unignore_plugin_issue,
            validate_file_opener_command
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
