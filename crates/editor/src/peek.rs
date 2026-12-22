use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use collections::{HashMap, HashSet};
use file_icons::FileIcons;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, HighlightStyle,
    InteractiveElement, IntoElement, KeyContext, MouseButton, MouseDownEvent, ParentElement,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity,
    Window, div, px,
};
use language::Buffer;
use multi_buffer::{Anchor, MultiBufferOffset, MultiBufferSnapshot, ToPoint};
use project::{Location, Project};
use settings::Settings as _;
use text::{OffsetRangeExt as _, Point};
use ui::{
    ActiveTheme as _, ButtonCommon as _, Clickable as _, Color, FluentBuilder as _, Icon,
    IconButton, IconButtonShape, IconName, IconSize, Label, LabelCommon as _, LabelSize, Tooltip,
    h_flex, rems_from_px, v_flex,
};
use workspace::{PreviewTabsSettings, Workspace};

use crate::{
    Cancel, ClosePeek, CustomBlockId, Editor, EditorEvent, GotoDefinitionKind, HighlightKey,
    NextPeekResult, OpenPeekTarget, PeekDefinition, PeekReferences, PeekTypeDefinition,
    PrevPeekResult, RowHighlightOptions, SelectionEffects,
    display_map::{BlockContext, BlockPlacement, BlockProperties, BlockStyle, RenderBlock},
    hover_links,
    scroll::Autoscroll,
};

const PEEK_BLOCK_HEIGHT_LINES: u32 = 13;
const PEEK_BLOCK_EXPANDED_HEIGHT_LINES: u32 = 22;
const PEEK_SIDEBAR_WIDTH: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PeekKind {
    Definition,
    TypeDefinition,
    References,
}

impl PeekKind {
    fn title(self) -> &'static str {
        match self {
            Self::Definition => "Definition",
            Self::TypeDefinition => "Type Definition",
            Self::References => "References",
        }
    }
}

#[derive(Clone)]
pub(crate) struct PeekTarget {
    pub(crate) buffer: Entity<Buffer>,
    pub(crate) range: Range<Point>,
    pub(crate) file_name: SharedString,
    pub(crate) relative_dir: Option<SharedString>,
    pub(crate) line_preview: SharedString,
}

pub(crate) struct PeekState {
    block_id: CustomBlockId,
    view: Entity<PeekView>,
    focus_handle: FocusHandle,
}

struct PeekTargetRowHighlight;

pub(crate) struct PeekView {
    kind: PeekKind,
    targets: Vec<PeekTarget>,
    selected_index: usize,
    expanded: bool,
    focus_handle: FocusHandle,
    preview_editor: Entity<Editor>,
    parent_editor: WeakEntity<Editor>,
    project: Option<Entity<Project>>,
    workspace: Option<WeakEntity<Workspace>>,
    list_scroll_handle: ScrollHandle,
}

impl PeekView {
    fn new(
        kind: PeekKind,
        targets: Vec<PeekTarget>,
        parent_editor: WeakEntity<Editor>,
        project: Option<Entity<Project>>,
        workspace: Option<WeakEntity<Workspace>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_target = &targets[0];
        let focus_handle = cx.focus_handle();
        let preview_editor =
            build_preview_editor(initial_target, project.clone(), window, cx);
        Self {
            kind,
            targets,
            selected_index: 0,
            expanded: false,
            focus_handle,
            preview_editor,
            parent_editor,
            project,
            workspace,
            list_scroll_handle: ScrollHandle::new(),
        }
    }

    fn toggle_expanded(&mut self, cx: &mut Context<Self>) {
        self.expanded = !self.expanded;
        let height = if self.expanded {
            PEEK_BLOCK_EXPANDED_HEIGHT_LINES
        } else {
            PEEK_BLOCK_HEIGHT_LINES
        };
        if let Some(parent) = self.parent_editor.upgrade() {
            parent.update(cx, |editor, cx| {
                editor.resize_peek_block(height, cx);
            });
        }
        cx.notify();
    }

    fn preview_focus_handle(&self, cx: &App) -> FocusHandle {
        self.preview_editor.focus_handle(cx)
    }

    #[cfg(test)]
    pub(crate) fn target_count(&self) -> usize {
        self.targets.len()
    }

    #[cfg(test)]
    pub(crate) fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub(crate) fn select_target(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.targets.get(index).cloned() else {
            return;
        };
        let was_focused = self.focus_handle.contains_focused(window, cx);
        self.selected_index = index;
        self.list_scroll_handle.scroll_to_item(index);
        let same_buffer = self
            .preview_editor
            .read(cx)
            .buffer()
            .read(cx)
            .as_singleton()
            .is_some_and(|existing| existing == target.buffer);

        if same_buffer {
            focus_preview_target(&self.preview_editor, &target.range, window, cx);
        } else {
            self.preview_editor =
                build_preview_editor(&target, self.project.clone(), window, cx);
            if was_focused {
                let preview_focus_handle = self.preview_editor.focus_handle(cx);
                window.focus(&preview_focus_handle, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn select_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.targets.len() <= 1 {
            return;
        }
        let next = (self.selected_index + 1) % self.targets.len();
        self.select_target(next, window, cx);
    }

    pub(crate) fn select_prev(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.targets.len() <= 1 {
            return;
        }
        let prev = if self.selected_index == 0 {
            self.targets.len() - 1
        } else {
            self.selected_index - 1
        };
        self.select_target(prev, window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(parent) = self.parent_editor.upgrade() {
            parent.update(cx, |editor, cx| {
                editor.dismiss_peek(window, cx);
            });
        }
    }

    fn open_selected_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.targets.get(self.selected_index).cloned() else {
            return;
        };
        let parent_editor = self.parent_editor.upgrade();
        let workspace = self.workspace.as_ref().and_then(WeakEntity::upgrade);
        let target_point = target.range.start..target.range.start;

        if let Some(parent) = parent_editor {
            let is_same_buffer = parent
                .read(cx)
                .buffer()
                .read(cx)
                .as_singleton()
                .is_some_and(|buffer| buffer == target.buffer);

            parent.update(cx, |editor, cx| {
                editor.dismiss_peek(window, cx);
                if is_same_buffer {
                    editor.go_to_singleton_buffer_range(target_point.clone(), window, cx);
                    window.focus(&editor.focus_handle, cx);
                }
            });

            if is_same_buffer {
                return;
            }
        }

        if let Some(workspace) = workspace {
            let target_buffer = target.buffer.clone();
            window.defer(cx, move |window, cx| {
                let target_editor: Entity<Editor> = workspace.update(cx, |workspace, cx| {
                    let preview_tabs_settings = PreviewTabsSettings::get_global(cx);
                    workspace.open_project_item(
                        None,
                        target_buffer,
                        true,
                        true,
                        preview_tabs_settings.enable_keep_preview_on_code_navigation,
                        preview_tabs_settings.enable_preview_file_from_code_navigation,
                        window,
                        cx,
                    )
                });
                target_editor.update(cx, |editor, cx| {
                    editor.go_to_singleton_buffer_range(target_point, window, cx);
                });
            });
        }
    }
}

impl Focusable for PeekView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PeekView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(selected_target) = self.targets.get(self.selected_index) else {
            return v_flex().id("editor-peek-view");
        };
        let colors = cx.theme().colors();
        let show_sidebar = self.targets.len() > 1;
        let file_icon = FileIcons::get_icon(Path::new(selected_target.file_name.as_ref()), cx);
        let line_number = selected_target.range.start.row + 1;
        let header_bg = colors.panel_background;
        let sidebar_bg = colors.panel_background;
        let border_color = colors.border_variant;
        let accent_border = colors.border_focused;
        let selected_row_bg = colors.ghost_element_selected;
        let hover_row_bg = colors.ghost_element_hover;

        let mut key_context = KeyContext::default();
        key_context.add("Editor");
        key_context.add("peeking");

        v_flex()
            .id("editor-peek-view")
            .track_focus(&self.focus_handle)
            .key_context(key_context)
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(colors.editor_background)
            .border_t_2()
            .border_b_1()
            .border_color(accent_border)
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
            })
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClosePeek, window, cx| {
                this.close(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextPeekResult, window, cx| {
                this.select_next(window, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevPeekResult, window, cx| {
                this.select_prev(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenPeekTarget, window, cx| {
                this.open_selected_in_editor(window, cx);
            }))
            .child(
                h_flex()
                    .id("peek-header")
                    .w_full()
                    .min_w_0()
                    .h(px(28.))
                    .flex_none()
                    .px(px(10.))
                    .gap(px(8.))
                    .items_center()
                    .justify_between()
                    .overflow_hidden()
                    .bg(header_bg)
                    .border_b_1()
                    .border_color(border_color)
                    .child(
                        h_flex()
                            .id("peek-header-target")
                            .min_w_0()
                            .flex_1()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .overflow_hidden()
                            .tooltip(Tooltip::text("Open in Editor"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_selected_in_editor(window, cx);
                            }))
                            .child(
                                div().flex_none().child(
                                    Label::new(self.kind.title())
                                        .size(LabelSize::Custom(rems_from_px(11_f32)))
                                        .color(Color::Accent),
                                ),
                            )
                            .when_some(file_icon, |row, icon_path| {
                                row.child(
                                    div().flex_none().child(
                                        Icon::from_path(icon_path)
                                            .size(IconSize::Small)
                                            .color(Color::Muted),
                                    ),
                                )
                            })
                            .child(
                                div().min_w_0().overflow_hidden().child(
                                    Label::new(format!(
                                        "{}:{}",
                                        selected_target.file_name, line_number
                                    ))
                                    .size(LabelSize::Custom(rems_from_px(12_f32)))
                                    .color(Color::Default)
                                    .single_line()
                                    .truncate(),
                                ),
                            )
                            .when_some(selected_target.relative_dir.clone(), |row, dir| {
                                row.child(
                                    div().min_w_0().flex_1().overflow_hidden().child(
                                        Label::new(dir)
                                            .size(LabelSize::Custom(rems_from_px(11.5_f32)))
                                            .color(Color::Muted)
                                            .single_line()
                                            .truncate(),
                                    ),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(2.))
                            .when(show_sidebar, |controls| {
                                controls
                                    .child(
                                        Label::new(format!(
                                            "{} / {}",
                                            self.selected_index + 1,
                                            self.targets.len()
                                        ))
                                        .size(LabelSize::Custom(rems_from_px(11.5_f32)))
                                        .color(Color::Muted),
                                    )
                                    .child(
                                        IconButton::new("peek-prev", IconName::ArrowUp)
                                            .shape(IconButtonShape::Square)
                                            .icon_size(IconSize::XSmall)
                                            .tooltip(Tooltip::text("Previous Result (Shift+F4)"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.select_prev(window, cx);
                                            })),
                                    )
                                    .child(
                                        IconButton::new("peek-next", IconName::ArrowDown)
                                            .shape(IconButtonShape::Square)
                                            .icon_size(IconSize::XSmall)
                                            .tooltip(Tooltip::text("Next Result (F4)"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.select_next(window, cx);
                                            })),
                                    )
                            })
                            .child(
                                IconButton::new(
                                    "peek-toggle-height",
                                    if self.expanded {
                                        IconName::FoldVertical
                                    } else {
                                        IconName::ExpandVertical
                                    },
                                )
                                .shape(IconButtonShape::Square)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::text(if self.expanded {
                                    "Compact Peek Height"
                                } else {
                                    "Expand Peek Height"
                                }))
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    this.toggle_expanded(cx);
                                })),
                            )
                            .child(
                                IconButton::new("peek-open-editor", IconName::ArrowUpRight)
                                    .shape(IconButtonShape::Square)
                                    .icon_size(IconSize::XSmall)
                                    .tooltip(Tooltip::text("Open in Editor (Cmd+Enter)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_selected_in_editor(window, cx);
                                    })),
                            )
                            .child(
                                IconButton::new("peek-close", IconName::Close)
                                    .shape(IconButtonShape::Square)
                                    .icon_size(IconSize::XSmall)
                                    .tooltip(Tooltip::text("Close Peek (Esc)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .child(self.preview_editor.clone()),
                    )
                    .when(show_sidebar, |body| {
                        body.child(
                            v_flex()
                                .id("peek-results-sidebar")
                                .w(px(PEEK_SIDEBAR_WIDTH))
                                .flex_none()
                                .h_full()
                                .bg(sidebar_bg)
                                .border_l_1()
                                .border_color(border_color)
                                .p(px(4.))
                                .gap(px(2.))
                                .overflow_y_scroll()
                                .track_scroll(&self.list_scroll_handle)
                                .children(self.targets.iter().enumerate().map(|(ix, target)| {
                                    let is_selected = ix == self.selected_index;
                                    let target_line = target.range.start.row + 1;
                                    let item_icon = FileIcons::get_icon(
                                        Path::new(target.file_name.as_ref()),
                                        cx,
                                    );
                                    v_flex()
                                        .id(("peek-target-item", ix))
                                        .w_full()
                                        .px(px(6.))
                                        .py(px(4.))
                                        .rounded_md()
                                        .cursor_pointer()
                                        .when(is_selected, |row| row.bg(selected_row_bg))
                                        .when(!is_selected, |row| {
                                            row.hover(move |style| style.bg(hover_row_bg))
                                        })
                                        .on_click(cx.listener(
                                            move |this, event: &gpui::ClickEvent, window, cx| {
                                                this.select_target(ix, window, cx);
                                                if event.click_count() > 1 {
                                                    this.open_selected_in_editor(window, cx);
                                                }
                                            },
                                        ))
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .items_center()
                                                .gap(px(5.))
                                                .when_some(item_icon, |row, icon_path| {
                                                    row.child(
                                                        Icon::from_path(icon_path)
                                                            .size(IconSize::XSmall)
                                                            .color(Color::Muted),
                                                    )
                                                })
                                                .child(
                                                    Label::new(format!(
                                                        "{}:{}",
                                                        target.file_name, target_line
                                                    ))
                                                    .size(LabelSize::Custom(rems_from_px(11.5_f32)))
                                                    .color(if is_selected {
                                                        Color::Default
                                                    } else {
                                                        Color::Muted
                                                    })
                                                    .single_line()
                                                    .truncate(),
                                                ),
                                        )
                                        .when(!target.line_preview.is_empty(), |col| {
                                            col.child(
                                                Label::new(target.line_preview.clone())
                                                    .size(LabelSize::Custom(rems_from_px(11_f32)))
                                                    .color(Color::Muted)
                                                    .alpha(0.78)
                                                    .single_line()
                                                    .truncate(),
                                            )
                                        })
                                })),
                        )
                    }),
            )
    }
}

fn build_preview_editor(
    target: &PeekTarget,
    project: Option<Entity<Project>>,
    window: &mut Window,
    cx: &mut Context<PeekView>,
) -> Entity<Editor> {
    let buffer = target.buffer.clone();
    let target_range = target.range.clone();
    let editor = cx.new(|cx| {
        let mut editor = Editor::for_buffer(buffer, project, window, cx);
        editor.set_show_cursor_when_unfocused(true, cx);
        editor
    });
    focus_preview_target(&editor, &target_range, window, cx);
    editor
}

fn focus_preview_target(
    preview_editor: &Entity<Editor>,
    target_range: &Range<Point>,
    window: &mut Window,
    cx: &mut App,
) {
    let target_range = target_range.clone();
    preview_editor.update(cx, |editor, cx| {
        let snapshot = editor.buffer().read(cx).snapshot(cx);
        let Some(buffer) = editor.buffer().read(cx).as_singleton() else {
            return;
        };
        let Some(start) = editor
            .buffer()
            .read(cx)
            .buffer_point_to_anchor(&buffer, target_range.start, cx)
        else {
            return;
        };
        let end = editor
            .buffer()
            .read(cx)
            .buffer_point_to_anchor(&buffer, target_range.end, cx)
            .unwrap_or(start);

        let row = target_range.start.row;
        let row_start = snapshot.anchor_before(Point::new(row, 0));
        let row_end = snapshot.anchor_after(Point::new(row, snapshot.line_len(multi_buffer::MultiBufferRow(row))));

        editor.clear_row_highlights::<PeekTargetRowHighlight>();
        editor.highlight_rows::<PeekTargetRowHighlight>(
            row_start..row_end,
            |cx| cx.theme().colors().editor_active_line_background,
            RowHighlightOptions {
                include_gutter: true,
                ..Default::default()
            },
            cx,
        );

        let token_ranges = if start != end {
            vec![start..end]
        } else {
            Vec::new()
        };
        editor.highlight_text(
            HighlightKey::DocumentHighlightRead,
            token_ranges,
            HighlightStyle {
                background_color: Some(cx.theme().colors().search_match_background),
                ..Default::default()
            },
            cx,
        );

        editor.change_selections(
            SelectionEffects::scroll(Autoscroll::center()),
            window,
            cx,
            |selections| {
                selections.select_anchor_ranges([start..start]);
            },
        );
    });
}

fn build_peek_target(location: Location, cx: &App) -> PeekTarget {
    let buffer_ref = location.buffer.read(cx);
    let range = location.range.to_point(buffer_ref);
    let (file_name, relative_dir) = if let Some(file) = buffer_ref.file() {
        let file_name: SharedString = file.file_name(cx).to_string().into();
        let full_path = file.path().as_unix_str();
        let relative_dir = full_path
            .strip_suffix(file_name.as_ref())
            .map(|dir| dir.trim_end_matches('/'))
            .filter(|dir| !dir.is_empty())
            .map(|dir| SharedString::from(dir.to_string()));
        (file_name, relative_dir)
    } else {
        (SharedString::from("Untitled"), None)
    };

    let row = range.start.row;
    let line_len = buffer_ref.line_len(row);
    let line_preview: String = buffer_ref
        .text_for_range(Point::new(row, 0)..Point::new(row, line_len))
        .collect();
    let line_preview = SharedString::from(line_preview.trim().to_string());

    PeekTarget {
        buffer: location.buffer,
        range,
        file_name,
        relative_dir,
        line_preview,
    }
}

fn dedup_locations(locations: Vec<Location>, cx: &App) -> Vec<Location> {
    let mut seen = HashSet::default();
    let mut deduped = Vec::new();
    for location in locations {
        let buffer_ref = location.buffer.read(cx);
        let range = location.range.to_point(buffer_ref);
        let key = (buffer_ref.remote_id(), range.start, range.end);
        if seen.insert(key) {
            deduped.push(location);
        }
    }
    deduped
}

fn render_peek_block(view: Entity<PeekView>) -> RenderBlock {
    Arc::new(move |cx: &mut BlockContext| {
        div()
            .block_mouse_except_scroll()
            .w_full()
            .pr(cx.margins.right)
            .h(cx.line_height * cx.height as f32)
            .child(view.clone())
            .into_any_element()
    })
}

fn reveal_peek_block_below(position: Anchor, snapshot: &MultiBufferSnapshot) -> Autoscroll {
    let row_below = position.to_point(snapshot).row + 1;
    if row_below > snapshot.max_point().row {
        return Autoscroll::center().for_anchor(position);
    }
    Autoscroll::fit().for_anchor(snapshot.anchor_before(Point::new(row_below, 0)))
}

impl Editor {
    pub fn has_active_peek(&self) -> bool {
        self.active_peek.is_some()
    }

    pub fn dismiss_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.peek_request_id = self.peek_request_id.wrapping_add(1);
        let Some(state) = self.active_peek.take() else {
            return false;
        };
        let peek_focused = state.focus_handle.contains_focused(window, cx);
        self.remove_blocks(HashSet::from_iter([state.block_id]), None, cx);
        if peek_focused {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
        true
    }

    pub fn close_peek(&mut self, _: &ClosePeek, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dismiss_peek(window, cx) {
            cx.propagate();
        }
    }

    pub fn next_peek_result(
        &mut self,
        _: &NextPeekResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &self.active_peek else {
            cx.propagate();
            return;
        };
        state.view.update(cx, |view, cx| {
            view.select_next(window, cx);
        });
    }

    pub fn prev_peek_result(
        &mut self,
        _: &PrevPeekResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &self.active_peek else {
            cx.propagate();
            return;
        };
        state.view.update(cx, |view, cx| {
            view.select_prev(window, cx);
        });
    }

    pub fn open_peek_target(
        &mut self,
        _: &OpenPeekTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.active_peek.as_ref().map(|state| state.view.clone()) else {
            cx.propagate();
            return;
        };
        // Defer so `self` (the parent `Editor`) is released before `PeekView::open_selected_in_editor`
        // updates the parent editor to dismiss peek and navigate.
        window.defer(cx, move |window, cx| {
            view.update(cx, |view, cx| {
                view.open_selected_in_editor(window, cx);
            });
        });
    }

    pub(crate) fn resize_peek_block(&mut self, height_lines: u32, cx: &mut Context<Self>) {
        let Some(block_id) = self.active_peek.as_ref().map(|state| state.block_id) else {
            return;
        };
        self.resize_blocks(HashMap::from_iter([(block_id, height_lines)]), None, cx);
        cx.notify();
    }

    pub fn peek_definition(
        &mut self,
        _: &PeekDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool>> {
        self.peek_definition_of_kind(GotoDefinitionKind::Symbol, PeekKind::Definition, window, cx)
    }

    pub fn peek_type_definition(
        &mut self,
        _: &PeekTypeDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool>> {
        self.peek_definition_of_kind(
            GotoDefinitionKind::Type,
            PeekKind::TypeDefinition,
            window,
            cx,
        )
    }

    pub fn peek_references(
        &mut self,
        _: &PeekReferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool>> {
        if !self.mode.is_full() {
            return Task::ready(Ok(false));
        }
        let Some(project) = self.project.clone() else {
            return Task::ready(Ok(false));
        };
        let Some(references_task) = self.find_all_references_locations(&project, cx) else {
            return Task::ready(Ok(false));
        };
        let anchor = self.selections.newest_anchor().head();
        self.peek_request_id = self.peek_request_id.wrapping_add(1);
        let request_id = self.peek_request_id;

        cx.spawn_in(window, async move |editor, cx| {
            let locations = references_task.await?;
            if locations.is_empty() {
                return Ok(false);
            }
            editor.update_in(cx, |editor, window, cx| {
                if editor.peek_request_id != request_id {
                    return false;
                }
                let locations = dedup_locations(locations, cx);
                editor.open_peek_locations(PeekKind::References, anchor, locations, window, cx)
            })
        })
    }

    pub(crate) fn peek_definition_at_anchor(
        &mut self,
        anchor: Anchor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool>> {
        self.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
            selections.select_anchor_ranges([anchor..anchor]);
        });
        self.peek_definition(&PeekDefinition, window, cx)
    }

    pub(crate) fn peek_references_at_anchor(
        &mut self,
        anchor: Anchor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool>> {
        self.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
            selections.select_anchor_ranges([anchor..anchor]);
        });
        self.peek_references(&PeekReferences, window, cx)
    }

    fn peek_definition_of_kind(
        &mut self,
        goto_kind: GotoDefinitionKind,
        peek_kind: PeekKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool>> {
        if !self.mode.is_full() {
            return Task::ready(Ok(false));
        }
        let Some(provider) = self.semantics_provider.clone() else {
            return Task::ready(Ok(false));
        };
        let anchor = self.selections.newest_anchor().head();
        let head = self
            .selections
            .newest::<MultiBufferOffset>(&self.display_snapshot(cx))
            .head();
        let multi_buffer = self.buffer.read(cx);
        let Some((buffer, text_head)) = multi_buffer.text_anchor_for_position(head, cx) else {
            return Task::ready(Ok(false));
        };
        let Some(definitions_task) = provider.definitions(&buffer, text_head, goto_kind, cx) else {
            return Task::ready(Ok(false));
        };
        let project = self.project.clone();
        self.peek_request_id = self.peek_request_id.wrapping_add(1);
        let request_id = self.peek_request_id;

        cx.spawn_in(window, async move |editor, cx| {
            let definitions = definitions_task.await?.unwrap_or_default();
            let (filtered, fallback_definitions): (Vec<Location>, Vec<Location>) =
                cx.update(|_, cx| {
                    let filtered = dedup_locations(
                        definitions
                            .iter()
                            .filter(|link| {
                                hover_links::exclude_link_to_position(&buffer, &text_head, link, cx)
                            })
                            .map(|link| link.target.clone())
                            .collect(),
                        cx,
                    );
                    let all = dedup_locations(
                        definitions.into_iter().map(|link| link.target).collect(),
                        cx,
                    );
                    (filtered, all)
                })?;

            if !filtered.is_empty() {
                return editor.update_in(cx, |editor, window, cx| {
                    if editor.peek_request_id != request_id {
                        return false;
                    }
                    editor.open_peek_locations(peek_kind, anchor, filtered, window, cx)
                });
            }

            // Like Cursor/VS Code, peeking definition when already on the definition falls back to references.
            if goto_kind == GotoDefinitionKind::Symbol
                && let Some(project) = project
            {
                let references_task =
                    project.update(cx, |project, cx| project.references(&buffer, text_head, cx));
                if let Some(locations) = references_task.await?
                    && !locations.is_empty()
                {
                    return editor.update_in(cx, |editor, window, cx| {
                        if editor.peek_request_id != request_id {
                            return false;
                        }
                        let locations = dedup_locations(locations, cx);
                        editor.open_peek_locations(
                            PeekKind::References,
                            anchor,
                            locations,
                            window,
                            cx,
                        )
                    });
                }
            }

            if !fallback_definitions.is_empty() {
                return editor.update_in(cx, |editor, window, cx| {
                    if editor.peek_request_id != request_id {
                        return false;
                    }
                    editor.open_peek_locations(
                        peek_kind,
                        anchor,
                        fallback_definitions,
                        window,
                        cx,
                    )
                });
            }

            Ok(false)
        })
    }

    pub(crate) fn open_peek_locations(
        &mut self,
        kind: PeekKind,
        anchor: Anchor,
        locations: Vec<Location>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if locations.is_empty() || !self.mode.is_full() {
            return false;
        }
        self.dismiss_peek(window, cx);

        let targets: Vec<PeekTarget> = locations
            .into_iter()
            .map(|location| build_peek_target(location, cx))
            .collect();
        if targets.is_empty() {
            return false;
        }

        let parent_editor = cx.entity().downgrade();
        let project = self.project.clone();
        let workspace = self
            .workspace
            .as_ref()
            .map(|(workspace, _)| workspace.clone());
        let view = cx.new(|cx| {
            PeekView::new(
                kind,
                targets,
                parent_editor,
                project,
                workspace,
                window,
                cx,
            )
        });

        let snapshot = self.buffer().read(cx).snapshot(cx);
        let anchor_point = anchor.to_point(&snapshot);
        let line_anchor = snapshot.anchor_after(Point::new(anchor_point.row, 0));

        let block_ids = self.insert_blocks(
            [BlockProperties {
                style: BlockStyle::Sticky,
                placement: BlockPlacement::Below(line_anchor),
                height: Some(PEEK_BLOCK_HEIGHT_LINES),
                render: render_peek_block(view.clone()),
                priority: 0,
            }],
            Some(reveal_peek_block_below(line_anchor, &snapshot)),
            cx,
        );
        let Some(&block_id) = block_ids.first() else {
            return false;
        };

        let focus_handle = view.focus_handle(cx);
        let preview_focus_handle = view.read(cx).preview_focus_handle(cx);
        window.focus(&preview_focus_handle, cx);
        self.active_peek = Some(PeekState {
            block_id,
            view,
            focus_handle,
        });
        cx.emit(EditorEvent::FocusedIn);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::editor_lsp_test_context::EditorLspTestContext;
    use gpui::TestAppContext;
    use indoc::indoc;
    use util::path;

    #[gpui::test]
    async fn test_peek_definition_and_references_inline_block(cx: &mut TestAppContext) {
        crate::editor_tests::init_test(cx, |_| {});
        let mut cx = EditorLspTestContext::new_rust(
            lsp::ServerCapabilities {
                definition_provider: Some(lsp::OneOf::Left(true)),
                references_provider: Some(lsp::OneOf::Left(true)),
                ..Default::default()
            },
            cx,
        )
        .await;

        cx.set_state(indoc! {"
            struct Task {
                id: u32,
            }

            fn run(task: ˇTask) {
                let _ = task.id;
            }
        "});

        let file_uri = cx.buffer_lsp_url.clone();
        cx.set_request_handler::<lsp::request::GotoDefinition, _, _>({
            let file_uri = file_uri.clone();
            move |_, _, _| {
                let file_uri = file_uri.clone();
                async move {
                    Ok(Some(lsp::GotoDefinitionResponse::Scalar(lsp::Location {
                        uri: file_uri,
                        range: lsp::Range::new(
                            lsp::Position::new(0, 7),
                            lsp::Position::new(0, 11),
                        ),
                    })))
                }
            }
        });

        cx.set_request_handler::<lsp::request::References, _, _>({
            let file_uri = file_uri.clone();
            move |_, _, _| {
                let file_uri = file_uri.clone();
                async move {
                    Ok(Some(vec![
                        lsp::Location {
                            uri: file_uri.clone(),
                            range: lsp::Range::new(
                                lsp::Position::new(0, 7),
                                lsp::Position::new(0, 11),
                            ),
                        },
                        lsp::Location {
                            uri: file_uri,
                            range: lsp::Range::new(
                                lsp::Position::new(4, 13),
                                lsp::Position::new(4, 17),
                            ),
                        },
                    ]))
                }
            }
        });

        let opened = cx
            .update_editor(|editor, window, cx| editor.peek_definition(&PeekDefinition, window, cx))
            .await
            .expect("peek definition");
        assert!(opened, "PeekDefinition should open inline peek block");

        cx.update_editor(|editor, _window, cx| {
            let state = editor.active_peek.as_ref().expect("active peek state");
            assert_eq!(state.view.read(cx).target_count(), 1);
            assert_eq!(state.view.read(cx).selected_index(), 0);
            assert!(
                !state.view.read(cx).preview_editor.read(cx).has_pending_selection(),
                "focus_preview_target must not leave a dangling pending selection"
            );
        });

        // Toggling expanded height and closing from inside PeekView must not re-entrantly borrow.
        cx.run_until_parked();
        let peek_view = cx.editor(|editor, _window, _cx| {
            editor
                .active_peek
                .as_ref()
                .expect("active peek state")
                .view
                .clone()
        });
        cx.update(|_window, cx| {
            peek_view.update(cx, |view, cx| {
                assert!(!view.expanded);
                view.toggle_expanded(cx);
                assert!(view.expanded);
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            peek_view.update(cx, |view, cx| {
                view.close(window, cx);
            });
        });
        cx.editor(|editor, _window, _cx| {
            assert!(!editor.has_active_peek(), "PeekView::close should dismiss peek");
        });

        // PeekReferences should open multi-target peek and support Next/Prev cycling.
        let opened_refs = cx
            .update_editor(|editor, window, cx| editor.peek_references(&PeekReferences, window, cx))
            .await
            .expect("peek references");
        assert!(opened_refs, "PeekReferences should open inline peek block");

        cx.update_editor(|editor, window, cx| {
            let state = editor.active_peek.as_ref().expect("active peek refs");
            assert_eq!(state.view.read(cx).target_count(), 2);
            assert_eq!(state.view.read(cx).selected_index(), 0);
            editor.next_peek_result(&NextPeekResult, window, cx);
            assert_eq!(
                editor
                    .active_peek
                    .as_ref()
                    .unwrap()
                    .view
                    .read(cx)
                    .selected_index(),
                1
            );
            editor.prev_peek_result(&PrevPeekResult, window, cx);
            assert_eq!(
                editor
                    .active_peek
                    .as_ref()
                    .unwrap()
                    .view
                    .read(cx)
                    .selected_index(),
                0
            );
        });
        cx.run_until_parked();
        cx.update_editor(|editor, window, cx| {
            editor.open_peek_target(&OpenPeekTarget, window, cx);
        });
        cx.run_until_parked();
        cx.editor(|editor, _window, _cx| {
            assert!(
                !editor.has_active_peek(),
                "OpenPeekTarget dispatched on parent editor should dismiss peek without panicking"
            );
        });

        let _ = path!("dir/file.rs");
    }
}
