use std::sync::Arc;
use std::{path::Path, str};

use gpui::{App, SharedString};
use settings_content::FolderIndicator;
use theme::{Appearance, DEFAULT_ICON_THEME_NAME, GlobalTheme, IconTheme, ThemeRegistry};
use util::paths::PathExt;

#[derive(Debug)]
pub struct FileIcons {
    icon_theme: Arc<IconTheme>,
}

/// What a panel draws ahead of a directory's name, in render order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FolderIndicators {
    pub chevron: Option<SharedString>,
    pub icon: Option<SharedString>,
}

impl FileIcons {
    pub fn get(cx: &App) -> Self {
        Self {
            icon_theme: GlobalTheme::icon_theme(cx).clone(),
        }
    }

    pub fn get_icon(path: &Path, cx: &App) -> Option<SharedString> {
        let this = Self::get(cx);

        let get_icon_from_suffix = |suffix: &str| -> Option<SharedString> {
            this.icon_theme
                .file_stems
                .get(suffix)
                .or_else(|| this.icon_theme.file_suffixes.get(suffix))
                .and_then(|typ| this.get_icon_for_type(typ, cx))
        };
        // TODO: Associate a type with the languages and have the file's language
        //       override these associations

        if let Some(mut typ) = path.file_name().and_then(|typ| typ.to_str()) {
            // check if file name is in suffixes
            // e.g. catch file named `eslint.config.js` instead of `.eslint.config.js`
            let maybe_path = get_icon_from_suffix(typ);
            if maybe_path.is_some() {
                return maybe_path;
            }

            let mut first_prefix = None;
            while let Some((prefix, suffix)) = typ.split_once('.') {
                first_prefix.get_or_insert(prefix);
                let maybe_path = get_icon_from_suffix(suffix);
                if maybe_path.is_some() {
                    return maybe_path;
                }
                typ = suffix;
            }
            if let Some(prefix) = first_prefix.and_then(get_icon_from_suffix) {
                // check if stem (before first dot) is in stems
                // e.g. catch file named `Dockerfile.prod` or `Podfile.lock`
                return Some(prefix);
            }
        }

        // handle cases where the file extension is made up of multiple important
        // parts (e.g Component.stories.tsx) that refer to an alternative icon style
        if let Some(suffix) = path.multiple_extensions() {
            let maybe_path = get_icon_from_suffix(suffix.as_str());
            if maybe_path.is_some() {
                return maybe_path;
            }
        }

        // primary case: check if the files extension or the hidden file name
        // matches some icon path
        if let Some(suffix) = path.extension_or_hidden_file_name() {
            let maybe_path = get_icon_from_suffix(suffix);
            if maybe_path.is_some() {
                return maybe_path;
            }
        }

        // this _should_ only happen when the file is hidden (has leading '.')
        // and is not a "special" file we have an icon (e.g. not `.eslint.config.js`)
        // that should be caught above. In the remaining cases, we want to check
        // for a normal supported extension e.g. `.data.json` -> `json`
        let extension = path.extension().and_then(|ext| ext.to_str());
        if let Some(extension) = extension {
            let maybe_path = get_icon_from_suffix(extension);
            if maybe_path.is_some() {
                return maybe_path;
            }
        }
        this.get_icon_for_type("default", cx)
    }

    fn default_icon_theme(cx: &App) -> Option<Arc<IconTheme>> {
        let theme_registry = ThemeRegistry::global(cx);
        theme_registry.default_icon_theme().ok()
    }

    pub fn get_icon_for_type(&self, typ: &str, cx: &App) -> Option<SharedString> {
        fn get_icon_for_type(icon_theme: &Arc<IconTheme>, typ: &str) -> Option<SharedString> {
            icon_theme
                .file_icons
                .get(typ)
                .map(|icon_definition| icon_definition.path.clone())
        }

        get_icon_for_type(GlobalTheme::icon_theme(cx), typ).or_else(|| {
            Self::default_icon_theme(cx).and_then(|icon_theme| get_icon_for_type(&icon_theme, typ))
        })
    }

    pub fn get_folder_icon(expanded: bool, path: &Path, cx: &App) -> Option<SharedString> {
        fn named_folder_icon_from_theme(
            icon_theme: &Arc<IconTheme>,
            name: &str,
            expanded: bool,
        ) -> Option<SharedString> {
            let directory_icons = icon_theme
                .named_directory_icons
                .get(name)
                .or_else(|| {
                    name.bytes()
                        .any(|byte| byte.is_ascii_uppercase())
                        .then(|| name.to_ascii_lowercase())
                        .and_then(|lowercase| icon_theme.named_directory_icons.get(&lowercase))
                })?;

            if expanded {
                directory_icons.expanded.clone()
            } else {
                directory_icons.collapsed.clone()
            }
        }

        let name = path
            .file_name()
            .and_then(|file_name| file_name.to_str())
            .map(str::trim)
            .filter(|name| !name.is_empty());

        let active_icon_theme = GlobalTheme::icon_theme(cx);
        let appearance = if active_icon_theme.name.as_ref() == DEFAULT_ICON_THEME_NAME {
            GlobalTheme::theme(cx).appearance()
        } else {
            active_icon_theme.appearance
        };

        name.and_then(|name| {
            named_folder_icon_from_theme(active_icon_theme, name, expanded)
                .or_else(|| {
                    Self::default_icon_theme(cx).and_then(|icon_theme| {
                        named_folder_icon_from_theme(&icon_theme, name, expanded)
                    })
                })
                .or_else(|| bundled_named_folder_icon(name, appearance))
        })
        .or_else(|| {
            // If we can't find a specific folder icon for the folder at the given path, fall back to the generic folder
            // icon.
            Self::get_generic_folder_icon(expanded, cx)
        })
    }

    fn get_generic_folder_icon(expanded: bool, cx: &App) -> Option<SharedString> {
        fn get_generic_folder_icon(
            icon_theme: &Arc<IconTheme>,
            expanded: bool,
        ) -> Option<SharedString> {
            if expanded {
                icon_theme.directory_icons.expanded.clone()
            } else {
                icon_theme.directory_icons.collapsed.clone()
            }
        }

        get_generic_folder_icon(GlobalTheme::icon_theme(cx), expanded).or_else(|| {
            Self::default_icon_theme(cx)
                .and_then(|icon_theme| get_generic_folder_icon(&icon_theme, expanded))
        })
    }

    pub fn get_chevron_icon(expanded: bool, cx: &App) -> Option<SharedString> {
        fn get_chevron_icon(icon_theme: &Arc<IconTheme>, expanded: bool) -> Option<SharedString> {
            if expanded {
                icon_theme.chevron_icons.expanded.clone()
            } else {
                icon_theme.chevron_icons.collapsed.clone()
            }
        }

        get_chevron_icon(GlobalTheme::icon_theme(cx), expanded).or_else(|| {
            Self::default_icon_theme(cx)
                .and_then(|icon_theme| get_chevron_icon(&icon_theme, expanded))
        })
    }

    /// Resolves what a panel should draw ahead of a directory's name. Shared by every
    /// panel that exposes a `folder_indicator` setting so they stay in agreement.
    pub fn get_folder_indicators(
        indicator: FolderIndicator,
        expanded: bool,
        path: &Path,
        cx: &App,
    ) -> FolderIndicators {
        let chevron = indicator
            .shows_chevron()
            .then(|| Self::get_chevron_icon(expanded, cx))
            .flatten();
        let icon = indicator
            .shows_icon()
            .then(|| Self::get_folder_icon(expanded, path, cx))
            .flatten();

        FolderIndicators { chevron, icon }
    }
}

fn bundled_named_folder_icon(name: &str, appearance: Appearance) -> Option<SharedString> {
    let lowercase_storage;
    let normalized = if name.bytes().any(|byte| byte.is_ascii_uppercase()) {
        lowercase_storage = name.to_ascii_lowercase();
        lowercase_storage.as_str()
    } else {
        name
    };

    let (dark_path, light_path) = match normalized {
        "android" => (
            "images/folder_icons/folder_android_dark.svg",
            "images/folder_icons/folder_android_light.svg",
        ),
        "classes" => (
            "images/folder_icons/folder_compiled_dark.svg",
            "images/folder_icons/folder_compiled_light.svg",
        ),
        "database" | "db" => (
            "images/folder_icons/folder_database_dark.svg",
            "images/folder_icons/folder_database_light.svg",
        ),
        "docs" | "doc" | "documentation" | "man" | "legal" => (
            "images/folder_icons/folder_docs_dark.svg",
            "images/folder_icons/folder_docs_light.svg",
        ),
        "build" | "dist" | "out" | "target" | "node_modules" | ".next" | ".nuxt"
        | ".svelte-kit" | ".turbo" | ".cache" | "coverage" | ".venv" | "venv" | "__pycache__"
        | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".gradle" | "pods" | "deriveddata"
        | ".dart_tool" | ".terraform" | ".vercel" | ".netlify" | ".angular" | ".expo"
        | ".docusaurus" | ".astro" | ".output" | ".wrangler" | ".serverless" | ".aws-sam"
        | ".tox" | ".nox" | ".eggs" | ".ipynb_checkpoints" | ".hypothesis" | "htmlcov"
        | ".nyc_output" | ".parcel-cache" | ".vite" | ".sass-cache" | ".pnpm-store" | ".build"
        | ".swiftpm" | "xcuserdata" | "obj" | "bower_components" | "jspm_packages" | "tmp"
        | "temp" | "cache" => (
            "images/folder_icons/folder_excluded_dark.svg",
            "images/folder_icons/folder_excluded_light.svg",
        ),
        "framework" | "frameworks" => (
            "images/folder_icons/folder_framework_dark.svg",
            "images/folder_icons/folder_framework_light.svg",
        ),
        "generated" | "gen" | "__generated__" => (
            "images/folder_icons/folder_generated_dark.svg",
            "images/folder_icons/folder_generated_light.svg",
        ),
        "git" | ".git" | ".gitlab" | ".gitee" | ".githooks" | ".husky" => (
            "images/folder_icons/folder_git_dark.svg",
            "images/folder_icons/folder_git_light.svg",
        ),
        ".github" | "github" => (
            "images/folder_icons/folder_github_dark.svg",
            "images/folder_icons/folder_github_light.svg",
        ),
        "helpers" | "helper" | "utils" | "util" | "common" | "shared" => (
            "images/folder_icons/folder_helpers_dark.svg",
            "images/folder_icons/folder_helpers_light.svg",
        ),
        ".idea" | ".vscode" | ".agents" | ".codex" | ".antigravitycli" | ".antigravity"
        | ".claude" | ".gigacode" | ".codegraph" | ".omo" | ".opencode" | ".sisyphus" | ".trae"
        | ".cursor" | ".windsurf" | ".zed" | ".workbuddy" | "workbuddy" | ".qoder" | "qoder"
        | ".comate" | ".marscode" | ".codegeex" | ".iflycode" | ".fittencode" | ".lingma"
        | ".joycoder" | ".codearts" => (
            "images/folder_icons/folder_idea_dark.svg",
            "images/folder_icons/folder_idea_light.svg",
        ),
        "ios" | "macos" | "darwin" => (
            "images/folder_icons/folder_ios_dark.svg",
            "images/folder_icons/folder_ios_light.svg",
        ),
        "lib" | "libs" | "include" | "inc" | "headers" | "deps" | "third_party" | "third-party"
        | "external" => (
            "images/folder_icons/folder_library_dark.svg",
            "images/folder_icons/folder_library_light.svg",
        ),
        "logs" | "log" => (
            "images/folder_icons/folder_log_dark.svg",
            "images/folder_icons/folder_log_light.svg",
        ),
        ".mvn" => (
            "images/folder_icons/folder_maven_dark.svg",
            "images/folder_icons/folder_maven_light.svg",
        ),
        "migrations" | "migration" => (
            "images/folder_icons/folder_migrations_dark.svg",
            "images/folder_icons/folder_migrations_light.svg",
        ),
        "internal" | "port" | "ports" | "arch" | "bsp" | "hal" | "drivers" | "driver" | "board"
        | "boards" | "platform" | "modules" | "extensions" | "plugins" => (
            "images/folder_icons/folder_module_dark.svg",
            "images/folder_icons/folder_module_light.svg",
        ),
        "pkg" | "packages" => (
            "images/folder_icons/folder_package_dark.svg",
            "images/folder_icons/folder_package_light.svg",
        ),
        "cmd" | "cli" => (
            "images/folder_icons/folder_project_dark.svg",
            "images/folder_icons/folder_project_light.svg",
        ),
        "assets" | "asset" | "res" | "images" | "img" | "icons" | "fonts" | "media" | "styles"
        | "themes" => (
            "images/folder_icons/folder_resources_dark.svg",
            "images/folder_icons/folder_resources_light.svg",
        ),
        "resources" | "public" | "static" => (
            "images/folder_icons/folder_resources_root_dark.svg",
            "images/folder_icons/folder_resources_root_light.svg",
        ),
        "scripts" | "script" | "run" | ".run" | "bin" | "tools" | "tooling" => (
            "images/folder_icons/folder_run_dark.svg",
            "images/folder_icons/folder_run_light.svg",
        ),
        "server" => (
            "images/folder_icons/folder_server_dark.svg",
            "images/folder_icons/folder_server_light.svg",
        ),
        "config" | "configs" | "settings" | ".config" | "conf" | "configuration" | "ci" | ".ci"
        | "nix" => (
            "images/folder_icons/folder_settings_dark.svg",
            "images/folder_icons/folder_settings_light.svg",
        ),
        "src" | "source" | "sources" | "crates" | "app" | "apps" | "core" | "kernel" => (
            "images/folder_icons/folder_source_root_dark.svg",
            "images/folder_icons/folder_source_root_light.svg",
        ),
        "templates" | "template" | "examples" | "example" | "samples" => (
            "images/folder_icons/folder_templates_dark.svg",
            "images/folder_icons/folder_templates_light.svg",
        ),
        "testdata" => (
            "images/folder_icons/folder_test_dark.svg",
            "images/folder_icons/folder_test_light.svg",
        ),
        "fixtures" | "__fixtures__" | "__mocks__" | "__snapshots__" | "mocks" => (
            "images/folder_icons/folder_test_resources_root_dark.svg",
            "images/folder_icons/folder_test_resources_root_light.svg",
        ),
        "tests" | "test" | "__tests__" | "spec" | "specs" | "e2e" | "integration" | "benches"
        | "benchmarks" => (
            "images/folder_icons/folder_test_root_dark.svg",
            "images/folder_icons/folder_test_root_light.svg",
        ),
        "vendor" => (
            "images/folder_icons/folder_vendor_dark.svg",
            "images/folder_icons/folder_vendor_light.svg",
        ),
        "windows" => (
            "images/folder_icons/folder_windows_dark.svg",
            "images/folder_icons/folder_windows_light.svg",
        ),
        "web" | "www" | "wwwroot" | "public_html" | "htdocs" => (
            "images/folder_icons/folder_www_dark.svg",
            "images/folder_icons/folder_www_light.svg",
        ),
        _ => return None,
    };

    Some(SharedString::new_static(match appearance {
        Appearance::Dark => dark_path,
        Appearance::Light => light_path,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[gpui::test]
    fn test_folder_indicators_per_setting(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            theme::init(theme::LoadThemes::JustBase, cx);
        });

        let path = PathBuf::from("dir");

        cx.update(|cx| {
            let icon_only =
                FileIcons::get_folder_indicators(FolderIndicator::Icon, false, &path, cx);
            assert_eq!(icon_only.chevron, None);
            assert_eq!(
                icon_only.icon,
                Some("icons/file_icons/folder.svg".into()),
                "`icon` should draw the folder icon and no chevron"
            );

            let chevron_only =
                FileIcons::get_folder_indicators(FolderIndicator::Chevron, false, &path, cx);
            assert_eq!(
                chevron_only.chevron,
                Some("icons/file_icons/chevron_right.svg".into())
            );
            assert_eq!(
                chevron_only.icon, None,
                "`chevron` should draw the chevron and no folder icon"
            );

            let both = FileIcons::get_folder_indicators(FolderIndicator::Both, false, &path, cx);
            assert_eq!(
                both.chevron,
                Some("icons/file_icons/chevron_right.svg".into())
            );
            assert_eq!(both.icon, Some("icons/file_icons/folder.svg".into()));
        });
    }

    #[gpui::test]
    fn test_folder_indicators_reflect_expanded_state(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            theme::init(theme::LoadThemes::JustBase, cx);
        });

        let path = PathBuf::from("dir");

        cx.update(|cx| {
            let collapsed =
                FileIcons::get_folder_indicators(FolderIndicator::Both, false, &path, cx);
            assert_eq!(
                collapsed.chevron,
                Some("icons/file_icons/chevron_right.svg".into())
            );
            assert_eq!(collapsed.icon, Some("icons/file_icons/folder.svg".into()));

            let expanded = FileIcons::get_folder_indicators(FolderIndicator::Both, true, &path, cx);
            assert_eq!(
                expanded.chevron,
                Some("icons/file_icons/chevron_down.svg".into())
            );
            assert_eq!(
                expanded.icon,
                Some("icons/file_icons/folder_open.svg".into())
            );
        });
    }

    #[gpui::test]
    fn test_named_folder_icons_match_project_types_and_assets_exist(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(|cx| {
            theme::init(theme::LoadThemes::JustBase, cx);
        });

        cx.update(|cx| {
            let cases = [
                ("src", "images/folder_icons/folder_source_root_dark.svg"),
                ("SRC", "images/folder_icons/folder_source_root_dark.svg"),
                ("include", "images/folder_icons/folder_library_dark.svg"),
                ("docs", "images/folder_icons/folder_docs_dark.svg"),
                ("Docs", "images/folder_icons/folder_docs_dark.svg"),
                ("test", "images/folder_icons/folder_test_root_dark.svg"),
                ("build", "images/folder_icons/folder_excluded_dark.svg"),
                ("port", "images/folder_icons/folder_module_dark.svg"),
                ("scripts", "images/folder_icons/folder_run_dark.svg"),
                ("config", "images/folder_icons/folder_settings_dark.svg"),
                ("assets", "images/folder_icons/folder_resources_dark.svg"),
                (".github", "images/folder_icons/folder_github_dark.svg"),
                ("template", "images/folder_icons/folder_templates_dark.svg"),
            ];
            let assets_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
            for (folder_name, expected_dark) in cases {
                let resolved = FileIcons::get_folder_icon(false, Path::new(folder_name), cx);
                assert_eq!(
                    resolved.as_deref(),
                    Some(expected_dark),
                    "unexpected dark icon for folder `{folder_name}`"
                );
                assert!(
                    assets_root.join(expected_dark).is_file(),
                    "missing bundled dark folder icon: {expected_dark}"
                );
                let light = bundled_named_folder_icon(folder_name, Appearance::Light)
                    .expect("expected light variant");
                assert!(
                    light.ends_with("_light.svg"),
                    "expected light suffix for `{folder_name}`, got `{light}`"
                );
                assert!(
                    assets_root.join(light.as_ref()).is_file(),
                    "missing bundled light folder icon: {light}"
                );
            }

            assert_eq!(
                FileIcons::get_folder_icon(false, Path::new("custom_unmatched_dir"), cx),
                Some("icons/file_icons/folder.svg".into())
            );
        });
    }

    #[gpui::test]
    fn test_folder_indicator_default_is_icon(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            theme::init(theme::LoadThemes::JustBase, cx);
        });

        let path = PathBuf::from("dir");

        cx.update(|cx| {
            let default =
                FileIcons::get_folder_indicators(FolderIndicator::default(), false, &path, cx);
            assert_eq!(
                default,
                FileIcons::get_folder_indicators(FolderIndicator::Icon, false, &path, cx),
                "the default must stay `icon` so existing users see no change"
            );
        });
    }

    #[gpui::test]
    fn test_suffix_matches_take_precedence_over_prefixes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            theme::init(theme::LoadThemes::JustBase, cx);
        });

        cx.update(|cx| {
            assert_eq!(
                FileIcons::get_icon("mod.rs".as_ref(), cx),
                Some("icons/file_icons/rust.svg".into())
            );
            assert_eq!(
                FileIcons::get_icon("Dockerfile.rs".as_ref(), cx),
                Some("icons/file_icons/rust.svg".into())
            );
            assert_eq!(
                FileIcons::get_icon("go.mod".as_ref(), cx),
                Some("icons/file_icons/go.svg".into())
            );
        });
    }
}
