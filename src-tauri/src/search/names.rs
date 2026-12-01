use super::ripgrep::{
    expand_search_path, matches_modified_filter, normalize_glob_pattern, platform_default_excludes,
    ResultPathFilter,
};
use super::{PathKind, SearchMatch, SearchRequest};
use anyhow::{Context, Result};
use ignore::{overrides::OverrideBuilder, WalkBuilder};
use std::time::UNIX_EPOCH;

pub fn is_name_only(request: &SearchRequest) -> bool {
    request.query.trim().is_empty() && !request.path_query.trim().is_empty()
}

pub fn search_names(
    request: &SearchRequest,
    limit: usize,
    is_cancelled: impl Fn() -> bool,
    mut on_match: impl FnMut(SearchMatch),
) -> Result<()> {
    let root = std::path::absolute(expand_search_path(&request.path))?;
    root.metadata()
        .with_context(|| format!("Cannot access {}", root.display()))?;

    let mut request = request.clone();
    request.path = root.to_string_lossy().into_owned();
    let filter = ResultPathFilter::from_request(&request);
    let name = request.path_query.trim();
    let name = if request.case_sensitive {
        name.to_string()
    } else {
        name.to_lowercase()
    };

    let mut excludes = OverrideBuilder::new(if root.is_file() {
        root.parent().unwrap_or(&root)
    } else {
        &root
    });
    for pattern in &request.exclude_patterns {
        excludes.add(&format!("!{}", normalize_glob_pattern(pattern.clone())))?;
    }
    for pattern in platform_default_excludes(&root) {
        excludes.add(pattern)?;
    }

    let mut walker = WalkBuilder::new(&root);
    walker
        .standard_filters(request.respect_gitignore)
        .hidden(!request.hidden)
        .follow_links(request.follow_symlinks)
        .overrides(excludes.build()?)
        .filter_entry(move |entry| {
            let name = entry.file_name();
            entry.depth() == 0
                || !entry.file_type().is_some_and(|kind| kind.is_dir())
                || !(request.ignore_node_modules && name == "node_modules"
                    || request.ignore_build_artifacts
                        && [
                            "dist",
                            "build",
                            "target",
                            ".svelte-kit",
                            ".next",
                            "coverage",
                        ]
                        .iter()
                        .any(|part| name == *part))
        });

    let search_directory = root.is_dir();
    let mut found = 0;
    for entry in walker.build() {
        if is_cancelled() {
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        if search_directory && entry.depth() == 0 {
            continue;
        }
        let path = entry.path();
        let entry_name = entry.file_name().to_string_lossy();
        let matches_name = if request.case_sensitive {
            entry_name.contains(&name)
        } else {
            entry_name.to_lowercase().contains(&name)
        };
        if !matches_name || !filter.matches_globs(path) {
            continue;
        }

        let Ok(metadata) = path.metadata() else {
            continue;
        };
        let path_kind = if metadata.is_dir() {
            PathKind::Folder
        } else if metadata.is_file() {
            PathKind::File
        } else {
            continue;
        };
        let file_size = (path_kind == PathKind::File).then(|| metadata.len());
        let modified_secs = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|elapsed| elapsed.as_secs());
        let result = SearchMatch {
            path: path.to_string_lossy().into_owned(),
            path_kind: Some(path_kind),
            preview_path: None,
            display_context: None,
            plugin_id: None,
            meta_outdated: None,
            line_number: 0,
            line_text: String::new(),
            submatches: Vec::new(),
            absolute_offset: None,
            file_size,
            modified_secs,
        };
        if matches_modified_filter(&result, request.modified_after) {
            on_match(result);
            found += 1;
            if found >= limit {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_name_only, search_names, PathKind, SearchRequest};
    use std::fs;

    #[test]
    fn name_only_finds_empty_files_and_folders_by_basename() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write(root.join("some_example.txt"), []).unwrap();
        fs::File::create(root.join("large_example.txt"))
            .unwrap()
            .set_len(11 * 1024 * 1024)
            .unwrap();
        fs::create_dir(root.join("example-folder")).unwrap();
        fs::create_dir(root.join("EXAMPLE-empty-folder")).unwrap();
        fs::write(root.join("example-folder/other.txt"), b"example").unwrap();
        fs::write(root.join(".example-hidden.txt"), []).unwrap();

        let mut request: SearchRequest = serde_json::from_value(serde_json::json!({
            "query": " ",
            "path_query": "EXAMPLE",
            "path": root,
            "regex": true,
            "case_sensitive": false,
            "hidden": false,
            "include_patterns": [],
            "exclude_patterns": [],
            "follow_symlinks": false,
            "multiline": false,
            "context_lines": 0,
            "min_file_size": "",
            "max_file_size": "10M",
            "skip_binary": true,
            "encoding": "auto",
            "respect_gitignore": true,
            "ignore_node_modules": false,
            "ignore_build_artifacts": false
        }))
        .unwrap();

        assert!(is_name_only(&request));
        let collect = |request: &SearchRequest| {
            let mut results = Vec::new();
            search_names(
                request,
                100,
                || false,
                |result| {
                    let name = std::path::Path::new(&result.path).file_name().unwrap();
                    results.push((
                        name.to_string_lossy().into_owned(),
                        result.path_kind.unwrap(),
                    ));
                },
            )
            .unwrap();
            results.sort_by(|a, b| a.0.cmp(&b.0));
            results
        };
        assert_eq!(
            collect(&request),
            [
                ("EXAMPLE-empty-folder".into(), PathKind::Folder),
                ("example-folder".into(), PathKind::Folder),
                ("large_example.txt".into(), PathKind::File),
                ("some_example.txt".into(), PathKind::File),
            ]
        );

        request.exclude_patterns = vec!["example-folder".into()];
        assert_eq!(collect(&request).len(), 3);
        request.case_sensitive = true;
        assert_eq!(
            collect(&request),
            [("EXAMPLE-empty-folder".into(), PathKind::Folder)]
        );

        let mut count = 0;
        search_names(&request, 100, || true, |_| count += 1).unwrap();
        assert_eq!(count, 0);
        request.query = "example".to_string();
        assert!(!is_name_only(&request));
    }
}
