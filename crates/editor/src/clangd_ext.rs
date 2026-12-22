use anyhow::Context as _;
use gpui::{App, Context, Entity, TaskExt, Window};
use language::{Buffer, Language};
use project::{
    Project, ProjectItem as _, ProjectPath, lsp_store::lsp_ext_command::SwitchSourceHeaderResult,
};
use rpc::proto;
use url::Url;
use util::{
    paths::{PathStyle, UrlExt as _},
    rel_path::{RelPath, RelPathBuf},
};
use workspace::{OpenOptions, OpenVisible};

use crate::lsp_ext::find_specific_language_server_in_selection;
use crate::{Editor, SwitchSourceHeader, element::register_action};

use project::lsp_store::clangd_ext::CLANGD_SERVER_NAME;

const HEADER_EXTENSIONS: &[&str] = &["h", "hpp", "hh", "hxx", "h++", "inl"];
const SOURCE_EXTENSIONS: &[&str] = &["c", "cpp", "cc", "cxx", "c++", "mm", "m"];

fn is_c_language(language: &Language) -> bool {
    matches!(
        language.name().as_ref(),
        "C++" | "C" | "Objective-C" | "Objective-C++"
    )
}

fn counterpart_extensions(extension: &str) -> Option<&'static [&'static str]> {
    let lower = extension.to_ascii_lowercase();
    if HEADER_EXTENSIONS.contains(&lower.as_str()) {
        Some(SOURCE_EXTENSIONS)
    } else if SOURCE_EXTENSIONS.contains(&lower.as_str()) {
        Some(HEADER_EXTENSIONS)
    } else {
        None
    }
}

fn is_c_family_path(path: &RelPath) -> bool {
    path.extension()
        .is_some_and(|extension| counterpart_extensions(extension).is_some())
}

fn mirrored_directory_candidates(path: &RelPath, stem: &str, target_ext: &str) -> Vec<RelPathBuf> {
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let components: Vec<&str> = parent.components().collect();
    let file_name = format!("{stem}.{target_ext}");
    let swaps: &[(&str, &[&str])] = &[
        ("src", &["include", "inc"]),
        ("source", &["include", "inc"]),
        ("sources", &["include", "inc"]),
        ("include", &["src", "source", "sources"]),
        ("inc", &["src", "source", "sources"]),
    ];

    let mut candidates = Vec::new();
    for (index, component) in components.iter().enumerate() {
        let lower = component.to_ascii_lowercase();
        for &(from, replacements) in swaps {
            if lower == from {
                for replacement in replacements {
                    let mut parts: Vec<&str> = components.clone();
                    parts[index] = replacement;
                    let mut joined = parts.join("/");
                    if !joined.is_empty() {
                        joined.push('/');
                    }
                    joined.push_str(&file_name);
                    if let Ok(candidate) = RelPath::from_unix_str(&joined) {
                        candidates.push(candidate.to_owned());
                    }
                }
            }
        }
    }
    candidates
}

fn common_prefix_components(left: &RelPath, right: &RelPath) -> usize {
    left.components()
        .zip(right.components())
        .take_while(|(a, b)| a == b)
        .count()
}

fn resolve_counterpart_rel_path<'a>(
    current_path: &RelPath,
    all_file_paths: impl IntoIterator<Item = &'a RelPath>,
) -> Option<RelPathBuf> {
    let extension = current_path.extension()?;
    let target_extensions = counterpart_extensions(extension)?;
    let stem = current_path.file_stem()?;

    let all_paths: Vec<&RelPath> = all_file_paths.into_iter().collect();

    // 1. Exact sibling in the same directory.
    if let Some(parent) = current_path.parent() {
        for target_ext in target_extensions {
            let file_name = format!("{stem}.{target_ext}");
            let sibling_str = if parent.is_empty() {
                file_name
            } else {
                format!("{}/{file_name}", parent.as_unix_str())
            };
            if let Ok(sibling) = RelPath::from_unix_str(&sibling_str)
                && all_paths.iter().any(|path| *path == sibling)
            {
                return Some(sibling.to_owned());
            }
        }
    }

    // 2. Mirrored src/ <-> include/ directory structure.
    for target_ext in target_extensions {
        for candidate in mirrored_directory_candidates(current_path, stem, target_ext) {
            if all_paths.iter().any(|path| *path == &*candidate) {
                return Some(candidate);
            }
        }
    }

    // 3. Best matching stem anywhere in the worktree (closest directory + extension priority).
    let mut best: Option<(usize, usize, &RelPath)> = None;
    for candidate in all_paths {
        if candidate == current_path {
            continue;
        }
        if candidate.file_stem() != Some(stem) {
            continue;
        }
        let Some(ext) = candidate.extension() else {
            continue;
        };
        let ext_lower = ext.to_ascii_lowercase();
        let Some(ext_rank) = target_extensions
            .iter()
            .position(|allowed| *allowed == ext_lower.as_str())
        else {
            continue;
        };
        let shared = common_prefix_components(current_path, candidate);
        let replace = match best {
            None => true,
            Some((best_shared, best_rank, best_path)) => {
                shared > best_shared
                    || (shared == best_shared && ext_rank < best_rank)
                    || (shared == best_shared
                        && ext_rank == best_rank
                        && candidate.as_unix_str().len() < best_path.as_unix_str().len())
            }
        };
        if replace {
            best = Some((shared, ext_rank, candidate));
        }
    }

    best.map(|(_, _, path)| path.to_owned())
}

pub(crate) fn is_c_family_buffer(buffer: &Buffer) -> bool {
    buffer
        .language()
        .is_some_and(|language| is_c_language(language))
        || buffer
            .file()
            .is_some_and(|file| is_c_family_path(file.path()))
}

fn find_counterpart_in_project(
    project: &Entity<Project>,
    buffer: &Entity<Buffer>,
    cx: &App,
) -> Option<ProjectPath> {
    let project_path = buffer.read(cx).project_path(cx)?;
    let worktree = project
        .read(cx)
        .worktree_for_id(project_path.worktree_id, cx)?;
    let worktree_ref = worktree.read(cx);
    let current_path = &project_path.path;
    let extension = current_path.extension()?;
    let target_extensions = counterpart_extensions(extension)?;
    let stem = current_path.file_stem()?;

    // 1. O(log N) exact sibling lookup in the same directory.
    if let Some(parent) = current_path.parent() {
        for target_ext in target_extensions {
            let file_name = format!("{stem}.{target_ext}");
            let sibling_str = if parent.is_empty() {
                file_name
            } else {
                format!("{}/{file_name}", parent.as_unix_str())
            };
            if let Ok(sibling) = RelPath::from_unix_str(&sibling_str)
                && worktree_ref
                    .entry_for_path(sibling)
                    .is_some_and(|entry| entry.is_file())
            {
                return Some(ProjectPath {
                    worktree_id: project_path.worktree_id,
                    path: sibling.into(),
                });
            }
        }
    }

    // 2. O(log N) mirrored src/ <-> include/ lookup.
    for target_ext in target_extensions {
        for candidate in mirrored_directory_candidates(current_path, stem, target_ext) {
            if worktree_ref
                .entry_for_path(&candidate)
                .is_some_and(|entry| entry.is_file())
            {
                return Some(ProjectPath {
                    worktree_id: project_path.worktree_id,
                    path: candidate.into(),
                });
            }
        }
    }

    // 3. Fallback: scan worktree files for closest matching stem.
    let target_rel_path = resolve_counterpart_rel_path(
        current_path,
        worktree_ref.files(false, 0).map(|entry| entry.path.as_ref()),
    )?;
    Some(ProjectPath {
        worktree_id: project_path.worktree_id,
        path: target_rel_path.into(),
    })
}

pub fn switch_source_header(
    editor: &mut Editor,
    _: &SwitchSourceHeader,
    window: &mut Window,
    cx: &mut Context<Editor>,
) {
    let Some(project) = editor.project.clone() else {
        return;
    };
    let Some(workspace) = editor.workspace() else {
        return;
    };

    let lsp_target =
        find_specific_language_server_in_selection(editor, cx, is_c_language, CLANGD_SERVER_NAME);

    let active_buffer = lsp_target
        .as_ref()
        .map(|(_, _, _, buffer)| buffer.clone())
        .or_else(|| {
            let head = editor.selections.newest_anchor().head();
            let multi_buffer = editor.buffer().read(cx);
            let snapshot = multi_buffer.snapshot(cx);
            snapshot
                .anchor_to_buffer_anchor(head)
                .and_then(|(buffer_anchor, _)| multi_buffer.buffer(buffer_anchor.buffer_id))
                .or_else(|| multi_buffer.as_singleton())
        });

    let Some(buffer) = active_buffer else {
        return;
    };

    let Some((_, _, server_to_query, lsp_buffer)) = lsp_target else {
        if let Some(target_path) = find_counterpart_in_project(&project, &buffer, cx) {
            workspace
                .update(cx, |workspace, cx| {
                    workspace.open_path(target_path, None, true, window, cx)
                })
                .detach_and_log_err(cx);
        }
        return;
    };

    let upstream_client = project.read(cx).lsp_store().read(cx).upstream_client();
    cx.spawn_in(window, async move |_editor, cx| {
        let source_file = lsp_buffer.read_with(cx, |buffer, _| {
            buffer
                .file()
                .map(|file| file.path())
                .map(|path| path.display(PathStyle::local()).to_string())
                .unwrap_or_else(|| "Unknown".to_string())
        });

        let lsp_result = if let Some((client, project_id)) = upstream_client {
            let buffer_id = lsp_buffer.read_with(cx, |buffer, _| buffer.remote_id());
            let request = proto::LspExtSwitchSourceHeader {
                project_id,
                buffer_id: buffer_id.to_proto(),
                server_id: server_to_query.to_proto(),
            };
            client
                .request(request)
                .await
                .map(|response| SwitchSourceHeaderResult(response.target_file))
        } else {
            project
                .update(cx, |project, cx| {
                    project.request_lsp(
                        lsp_buffer.clone(),
                        project::LanguageServerToQuery::Other(server_to_query),
                        project::lsp_store::lsp_ext_command::SwitchSourceHeader {
                            server_id: server_to_query,
                        },
                        cx,
                    )
                })
                .await
        };

        let switch_source_header = match lsp_result {
            Ok(result) if !result.0.is_empty() => result,
            Ok(_) => {
                let fallback_path = cx.update(|_, cx| {
                    find_counterpart_in_project(&project, &lsp_buffer, cx)
                })?;
                if let Some(target_path) = fallback_path {
                    return workspace
                        .update_in(cx, |workspace, window, cx| {
                            workspace.open_path(target_path, None, true, window, cx)
                        })?
                        .await
                        .map(|_| ());
                }
                return Ok(());
            }
            Err(err) => {
                let fallback_path = cx.update(|_, cx| {
                    find_counterpart_in_project(&project, &lsp_buffer, cx)
                })?;
                if let Some(target_path) = fallback_path {
                    log::warn!(
                        "clangd switch source/header failed for \"{source_file}\" ({err:#}); using project fallback"
                    );
                    return workspace
                        .update_in(cx, |workspace, window, cx| {
                            workspace.open_path(target_path, None, true, window, cx)
                        })?
                        .await
                        .map(|_| ());
                }
                return Err(err).with_context(|| {
                    format!("Switch source/header request failed for \"{source_file}\"")
                });
            }
        };

        let path_style = workspace.update(cx, |ws, cx| ws.path_style(cx));
        let path = Url::parse(&switch_source_header.0).with_context(|| {
            format!(
                "Parsing URL \"{}\" returned from switch source/header failed",
                switch_source_header.0
            )
        })?;
        let path = path.to_file_path_ext(path_style).map_err(|()| {
            anyhow::anyhow!(
                "URL conversion to file path failed for \"{}\" (from \"{source_file}\")",
                switch_source_header.0
            )
        })?;

        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(
                    path,
                    OpenOptions {
                        visible: Some(OpenVisible::None),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            })
            .with_context(|| {
                format!(
                    "Switch source/header could not open \"{}\" in workspace",
                    switch_source_header.0
                )
            })?
            .await
            .map(|_| ())
    })
    .detach_and_log_err(cx);
}

pub fn apply_related_actions(editor: &Entity<Editor>, window: &mut Window, cx: &mut App) {
    let has_c_buffer = editor
        .read(cx)
        .buffer()
        .read(cx)
        .all_buffers()
        .into_iter()
        .any(|buffer| is_c_family_buffer(buffer.read(cx)));
    if has_c_buffer {
        register_action(editor, window, switch_source_header);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use util::rel_path::rel_path;

    #[test]
    fn test_resolve_counterpart_rel_path_prefers_sibling_then_mirrored_then_closest() {
        let files = [
            rel_path("src/kernel/task.c"),
            rel_path("src/kernel/task.h"),
            rel_path("src/drivers/uart.c"),
            rel_path("include/drivers/uart.h"),
            rel_path("kernel/sched.c"),
            rel_path("arch/arm/sched.h"),
            rel_path("kernel/internal/sched.h"),
        ];

        assert_eq!(
            resolve_counterpart_rel_path(rel_path("src/kernel/task.c"), files).as_deref(),
            Some(rel_path("src/kernel/task.h"))
        );
        assert_eq!(
            resolve_counterpart_rel_path(rel_path("src/kernel/task.h"), files).as_deref(),
            Some(rel_path("src/kernel/task.c"))
        );
        assert_eq!(
            resolve_counterpart_rel_path(rel_path("src/drivers/uart.c"), files).as_deref(),
            Some(rel_path("include/drivers/uart.h"))
        );
        assert_eq!(
            resolve_counterpart_rel_path(rel_path("include/drivers/uart.h"), files).as_deref(),
            Some(rel_path("src/drivers/uart.c"))
        );
        assert_eq!(
            resolve_counterpart_rel_path(rel_path("kernel/sched.c"), files).as_deref(),
            Some(rel_path("kernel/internal/sched.h"))
        );
    }
}
