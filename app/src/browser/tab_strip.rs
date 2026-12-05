//! The tabs across the top of the window, as Settings can have them:
//! favorites, then pins and folders, then Today's tabs, on the window's own
//! title bar. There is no sidebar: the space's name opens a menu of the
//! spaces, with downloads and media under them, and a folder opens a menu
//! of its tabs. Compact has the address in the same row; Docked has it in
//! a bar under it.

use gpui::{
    div, point, prelude::*, px, rgba, AnyElement, Bounds, Context, DragMoveEvent, ElementId,
    Focusable, InteractiveElement, MouseButton, MouseDownEvent, Pixels, Role, SharedString,
    Stateful, Window,
};

use super::{
    folders::Row, BrowserWindow, DraggedTab, DropSlot, Tab, ADDRESS_TITLEBAR_HEIGHT,
    TITLEBAR_ADDRESS_HEIGHT,
};
use crate::style::{colors, glass, icon, menu_separator, menu_surface};

/// A menu dropped from the strip.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StripMenu {
    /// The spaces, to switch between, and downloads and media.
    Space,
    /// The tabs in a folder.
    Folder(u64),
    /// What a right-click on the empty part of the strip or the sidebar
    /// offers: new tabs, clearing them, and the layout.
    Empty,
    /// The menu button's: spaces, new tabs and windows, Orbit's own pages, Quit.
    Settings,
}

const STRIP_MENU_WIDTH: f32 = 260.;
const STRIP_MENU_MAX_HEIGHT: f32 = 520.;
/// The address in Compact's row: as wide as this, narrower in a narrow
/// window.
const STRIP_ADDRESS_WIDTH: f32 = 360.;

/// A tab with its title, at its widest and narrowest. Past the narrowest,
/// which still reads a short title, the strip scrolls, the wheel too.
const TAB_MAX_WIDTH: f32 = 220.;
const TAB_MIN_WIDTH: f32 = 120.;
const TAB_HEIGHT: f32 = 28.;
/// A pin or a favorite: only its icon.
const ICON_TAB_WIDTH: f32 = 32.;
/// Narrower than this a tab that is not showing has no room for its close
/// button, which then waits for the pointer.
const CLOSE_ROOM: f32 = 96.;

/// Whether a tab held over a strip tab, `across` of the way along it, takes
/// its place: once it is over the half nearer to where it comes from, it
/// has passed the middle, so the two do not swap back and forth.
fn passes(from: Option<usize>, to: Option<usize>, across: f32) -> bool {
    match (from, to) {
        (Some(from), Some(to)) if from < to => across > 0.5,
        (Some(from), Some(to)) if from > to => across < 0.5,
        _ => true,
    }
}

impl BrowserWindow {
    /// Puts the sidebar away as the tabs go on top, and back as they leave,
    /// if it was kept open. Runs on every render: Settings can change it.
    pub(super) fn sync_tabs_on_top(&mut self) {
        let on_top = self.tabs_on_top();
        if on_top && self.show_sidebar {
            self.show_sidebar = false;
            self.sidebar_before_tabs = true;
            self.dock_slide = None;
            self.sidebar_slide = None;
        } else if !on_top && self.sidebar_before_tabs {
            self.sidebar_before_tabs = false;
            self.show_sidebar = true;
        }
        if on_top {
            self.peeking = false;
        } else if self
            .strip_menu
            .is_some_and(|(menu, _)| !matches!(menu, StripMenu::Empty | StripMenu::Settings))
        {
            self.strip_menu = None;
        }
    }

    /// Notes where an open menu is drawn, for the page's hole under it. A
    /// menu that moved redraws, so the hole follows it the next frame.
    pub(super) fn measure_menu(&self) -> impl IntoElement {
        let place = self.menu_place.clone();
        gpui::canvas(
            move |bounds, window, _| {
                if place.replace(Some(bounds)) != Some(bounds) {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// A click on a windowed page goes to the page's own window, and a menu
    /// never hears it as a click outside it. The page takes the focus,
    /// though: a menu takes it as it opens, and closes as the page has it.
    pub(super) fn close_menus_for_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open =
            self.tab_menu.is_some() || self.strip_menu.is_some() || self.folder_menu.is_some();
        if open && !self.menu_was_open {
            window.focus(&self.root_focus, cx);
        } else if open {
            let page_has_focus = self
                .tabs_in_view()
                .filter_map(|tab| tab.webview.as_ref())
                .any(|page| page.read(cx).focus_handle(cx).is_focused(window));
            if page_has_focus {
                self.tab_menu = None;
                self.strip_menu = None;
                self.folder_menu = None;
                cx.notify();
            }
        }
        self.menu_was_open =
            self.tab_menu.is_some() || self.strip_menu.is_some() || self.folder_menu.is_some();
        // The downloads menu holds the focus itself, for Escape: the page
        // taking it is the click outside.
        if self.downloads_open
            && self
                .tabs_in_view()
                .filter_map(|tab| tab.webview.as_ref())
                .any(|page| page.read(cx).focus_handle(cx).is_focused(window))
        {
            self.close_downloads_menu(cx);
        }
    }

    /// The hole a windowed page needs for a menu hanging over it. Each menu
    /// that can reach over the page measures itself with [`Self::measure_menu`].
    pub(super) fn menu_spot(&self, window: &mut Window) -> Option<(Bounds<Pixels>, Pixels)> {
        let open = self.tab_menu.is_some()
            || self.strip_menu.is_some()
            || self.folder_menu.is_some()
            || self.downloads_open
            || self.extensions_open;
        if !open {
            self.menu_place.set(None);
            return None;
        }
        // Its first frame has not been drawn: the next one has it.
        let place = self.menu_place.get();
        if place.is_none() {
            window.request_animation_frame();
        }
        // In the window's coordinates, as the page's other holes are.
        place.map(|place| (place, px(12.)))
    }

    /// The window's title bar with the tabs in it: the sidebar's toggle, the
    /// tabs, a new tab button, then room to drag the window by, Settings and
    /// the window's buttons.
    pub(super) fn render_tab_strip(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let space = self.space();
        let pins: Vec<Row> = space
            .tree()
            .rows(|_| true, false)
            .into_iter()
            .filter(|row| {
                matches!(
                    row,
                    Row::Pin { depth: 0, .. } | Row::Folder { depth: 0, .. }
                )
            })
            .collect();
        let today = &self.tabs()[self.pinned_count()..];
        let dragging = self.dragging_tab.is_some();
        let roomy = self.strip_tab_width(f32::from(window.viewport_size().width)) >= CLOSE_ROOM;
        let drop_target = |id: &'static str, symbol: &'static str, label: &'static str| {
            div()
                .id(id)
                .aria_label(label)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(ICON_TAB_WIDTH))
                .h(px(TAB_HEIGHT))
                .rounded(px(8.))
                .border_1()
                .border_dashed()
                .border_color(rgba(colors().stroke))
                .child(icon(symbol, rgba(colors().text_faint)))
        };
        let divider = |id: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(9.))
                .h(px(TAB_HEIGHT))
                .child(div().w(px(1.)).h(px(16.)).bg(rgba(colors().stroke)))
        };
        let strip =
            div()
                .id("tab-strip")
                .role(Role::TabList)
                .aria_label("Tabs")
                .flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .items_center()
                .gap(px(2.))
                .overflow_x_scroll()
                .children(space.favorites.iter().map(|tab| {
                    self.render_strip_tab(tab, DropSlot::Favorite(tab.id), true, roomy, cx)
                }))
                .when(space.favorites.is_empty() && dragging, |strip| {
                    strip.child(Self::strip_drop_zone(
                        drop_target("strip-favorites", "star", "Drop here for Favorites"),
                        DropSlot::FavoritesEnd,
                        cx,
                    ))
                })
                .when(!space.favorites.is_empty(), |strip| {
                    strip.child(divider("strip-after-favorites"))
                })
                .children(pins.iter().filter_map(|row| match *row {
                    Row::Pin { id, .. } => {
                        let tab = self.tabs().iter().find(|tab| tab.id == id)?;
                        Some(self.render_strip_tab(tab, DropSlot::Tab(id), true, roomy, cx))
                    }
                    Row::Folder { id, .. } => self.render_strip_folder(id, cx),
                }))
                .when(pins.is_empty() && dragging, |strip| {
                    strip.child(Self::strip_drop_zone(
                        drop_target("strip-pins", "pin", "Drop here to pin"),
                        DropSlot::PinnedStart,
                        cx,
                    ))
                })
                .when(!pins.is_empty() || dragging, |strip| {
                    strip.child(Self::strip_drop_zone(
                        divider("strip-after-pins"),
                        DropSlot::TodayStart,
                        cx,
                    ))
                })
                .children(
                    today.iter().map(|tab| {
                        self.render_strip_tab(tab, DropSlot::Tab(tab.id), false, roomy, cx)
                    }),
                )
                .child(Self::strip_drop_zone(
                    self.icon_button("strip-new-tab", "plus", true, cx, |this, window, cx| {
                        this.open_command_bar(true, window, cx)
                    })
                    .aria_label("New Tab")
                    .flex_shrink_0(),
                    DropSlot::TodayEnd,
                    cx,
                ))
                // The rest drags the window, and takes a tab to the end of Today.
                // Dragged by hand, not as Windows' caption: a right-click there
                // would bring up the system's window menu, not this one.
                .child(Self::strip_drop_zone(
                    div()
                        .id("strip-drag")
                        .flex_1()
                        .min_w(px(24.))
                        .h_full()
                        .on_mouse_down(MouseButton::Left, crate::style::window_drag_handle)
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                this.open_empty_menu(event.position, cx)
                            }),
                        ),
                    DropSlot::TodayEnd,
                    cx,
                ));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(ADDRESS_TITLEBAR_HEIGHT))
            .pl(px(8.))
            .gap(px(4.))
            .child(self.render_space_button(cx))
            .when(self.address_in_strip(), |row| {
                row.child(self.render_nav_buttons(cx)).child(
                    // A column, so the pill stretches across it.
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink(1.)
                        .w(px(STRIP_ADDRESS_WIDTH))
                        .min_w(px(160.))
                        .mr(px(4.))
                        .relative()
                        .child(self.render_address_bar(TITLEBAR_ADDRESS_HEIGHT, cx))
                        .child(self.measure_address()),
                )
            })
            .child(strip)
            .child(self.render_downloads_button(cx))
            .child(self.render_settings_button(cx))
            .child(crate::window_chrome::controls(window.is_maximized()))
            .into_any_element()
    }

    /// A tab in the strip: its icon and title, or only its icon for a pin
    /// or a favorite. The one showing is raised into glass, as in the
    /// sidebar.
    fn render_strip_tab(
        &self,
        tab: &Tab,
        slot: DropSlot,
        icon_only: bool,
        roomy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tab.id;
        let selected = self.shows_tab(id);
        let color = if selected {
            rgba(colors().text)
        } else if tab.webview.is_some() {
            rgba(colors().text_dim)
        } else {
            rgba(colors().text_faint)
        };
        let group = SharedString::from(format!("strip-tab-{id}"));
        let dragged = DraggedTab {
            id,
            title: SharedString::from(tab.label(cx)),
            icon: tab.icon,
            favicon: tab.favicon.clone(),
            ground: self.space().theme.tint().0,
            joining: self.tab_joining(),
        };
        let base = if selected {
            glass(div())
        } else {
            div().border_1().border_color(gpui::transparent_black())
        };
        let mark = match tab.webview.as_ref() {
            Some(page) if page.read(cx).is_loading() => Self::render_loading_mark(id, color.into()),
            _ => Self::render_tab_icon(tab, color.into()),
        };
        // Close shows on the tab showing, and on any wide enough for it
        // (`roomy`); on the others it waits for the pointer.
        Self::strip_drop_zone(base, slot, cx)
            .id(ElementId::NamedInteger("strip-tab".into(), id))
            .role(Role::Tab)
            .aria_label(self.tab_accessible_label(tab, cx))
            .aria_selected(selected)
            .on_drag(dragged, {
                let held = self.tab_grab();
                move |dragged, grab, _, cx| {
                    held.set(grab);
                    cx.new(|_| dragged.clone())
                }
            })
            .when(self.dragging_tab == Some(id), |tab| tab.opacity(0.35))
            .group(group.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(TAB_HEIGHT))
            .rounded(px(8.))
            .text_sm()
            .text_color(color)
            .map(|tab| match icon_only {
                true => tab.flex_shrink_0().w(px(ICON_TAB_WIDTH)).justify_center(),
                false => tab
                    .flex_1()
                    .min_w(px(TAB_MIN_WIDTH))
                    .max_w(px(TAB_MAX_WIDTH))
                    .pl(px(9.))
                    .pr(px(2.)),
            })
            .when(!selected, |tab| {
                tab.cursor_pointer()
                    .hover(|style| style.bg(rgba(colors().glass)))
                    .active(|style| style.bg(rgba(colors().glass_hover)))
            })
            .when(self.tab_menu_is_on(id), |tab| {
                tab.bg(rgba(colors().glass_hover))
            })
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if this.is_renaming_tab(id) {
                        return;
                    }
                    if event.click_count() == 2 && !icon_only {
                        this.start_tab_rename(id, window, cx);
                    } else {
                        this.activate(id, window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event, _, cx| this.open_tab_menu(id, event, cx)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| this.close_tab(id, window, cx)),
            )
            .child(mark)
            .when(!icon_only, |row| {
                row.child(self.render_tab_label(tab, cx))
                    .children(self.render_audio_button(tab, cx))
                    .child(
                        div()
                            .flex_shrink_0()
                            .when(!selected && !roomy, |close| {
                                close
                                    .invisible()
                                    .group_hover(group, |style| style.visible())
                            })
                            .child(
                                self.tab_button(
                                    ElementId::NamedInteger("strip-close-tab".into(), id),
                                    "x",
                                    cx,
                                    move |this, window, cx| this.close_tab(id, window, cx),
                                )
                                .aria_label("Close Tab"),
                            ),
                    )
            })
            // A pin or favorite has no room for marks beside its icon: the
            // first one rides on its corner.
            .when(icon_only, |tile| {
                tile.children(
                    self.render_request_mark(tab, cx)
                        .map(IntoElement::into_any_element)
                        .or_else(|| self.render_unread_badge(tab, cx))
                        .map(|mark| div().absolute().top(px(-3.)).right(px(-3.)).child(mark)),
                )
            })
            .into_any_element()
    }

    /// The space's name, which opens the menu of spaces.
    fn render_space_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.space().name.trim();
        let name = SharedString::from(if name.is_empty() { "Space" } else { name }.to_string());
        let open = self
            .strip_menu
            .is_some_and(|(menu, _)| menu == StripMenu::Space);
        div()
            .id("strip-space")
            .role(Role::Button)
            .aria_label(SharedString::from(match crate::updates::ready() {
                Some(_) => format!("Spaces, in {name}. An update is ready"),
                None => format!("Spaces, in {name}"),
            }))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .max_w(px(160.))
            .h(px(TAB_HEIGHT))
            .pl(px(8.))
            .pr(px(6.))
            .rounded(px(8.))
            .text_sm()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|style| style.bg(rgba(colors().glass_hover)))
            .when(open, |button| button.bg(rgba(colors().glass_hover)))
            .text_color(rgba(colors().text))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_strip_menu(StripMenu::Space, point(px(8.), px(0.)), cx);
                }),
            )
            .child(div().min_w_0().truncate().child(name))
            .child(icon("chevron-down", rgba(colors().text_dim)))
            .children(super::render_update_dot())
    }

    /// A folder of pins: its name, which opens a menu of its tabs. Tabs
    /// dropped on it go in it.
    fn render_strip_folder(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let folder = self.space().folders.iter().find(|folder| folder.id == id)?;
        let name = SharedString::from(folder.name.trim().to_string());
        let open = self
            .strip_menu
            .is_some_and(|(menu, _)| menu == StripMenu::Folder(id));
        // The tab showing is in it: the folder says so, as a tab would.
        let showing = self.folder_tabs(id).iter().any(|tab| self.shows_tab(*tab));
        let chip = if showing {
            glass(div())
        } else {
            div().border_1().border_color(gpui::transparent_black())
        };
        Some(
            Self::strip_drop_zone(chip, DropSlot::Folder(id), cx)
                .id(ElementId::NamedInteger("strip-folder".into(), id))
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Folder: {name}")))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(6.))
                .max_w(px(160.))
                .h(px(TAB_HEIGHT))
                .pl(px(8.))
                .pr(px(6.))
                .rounded(px(8.))
                .text_sm()
                .text_color(rgba(colors().text_dim))
                .cursor_pointer()
                .hover(|style| style.bg(rgba(colors().glass)))
                .when(open, |chip| chip.bg(rgba(colors().glass_hover)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let at = point(event.position.x - px(12.), px(0.));
                        this.toggle_strip_menu(StripMenu::Folder(id), at, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.strip_menu = None;
                        this.folder_menu = Some((id, event.position));
                        cx.notify();
                    }),
                )
                .child(icon(
                    if open { "folder-open" } else { "folder" },
                    rgba(colors().text_dim),
                ))
                .when(!name.is_empty(), |chip| {
                    chip.child(div().min_w_0().truncate().child(name))
                })
                .child(icon("chevron-down", rgba(colors().text_faint)))
                .into_any_element(),
        )
    }

    /// The pins in a folder and in the folders inside it, in order.
    fn folder_tabs(&self, folder: u64) -> Vec<u64> {
        let folders = &self.space().folders;
        let inside = |mut at: Option<u64>| {
            while let Some(id) = at {
                if id == folder {
                    return true;
                }
                at = folders.iter().find(|f| f.id == id).and_then(|f| f.parent);
            }
            false
        };
        self.tabs()
            .iter()
            .filter(|tab| tab.pinned && inside(tab.folder))
            .map(|tab| tab.id)
            .collect()
    }

    /// The menu for the empty part of the strip or the sidebar, where it
    /// was right-clicked.
    pub(super) fn open_empty_menu(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.tab_menu = None;
        self.strip_menu = Some((StripMenu::Empty, at));
        cx.notify();
    }

    /// Opens `menu` under the strip at `at`'s left, or closes it if it is
    /// the one open.
    fn toggle_strip_menu(
        &mut self,
        menu: StripMenu,
        at: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let open = self.strip_menu.is_some_and(|(open, _)| open == menu);
        self.strip_menu = (!open).then_some((menu, at));
        self.tab_menu = None;
        cx.notify();
    }

    /// The menu dropped from the strip, if one is open.
    pub(super) fn render_strip_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (menu, at) = self.strip_menu?;
        let close = |this: &mut Self| this.strip_menu = None;
        let mut items: Vec<AnyElement> = Vec::new();
        match menu {
            StripMenu::Empty => items = self.empty_menu_items(cx),
            StripMenu::Settings => items = self.settings_menu_items(cx),
            StripMenu::Space => {
                items = self.space_rows(false, cx);
                items.push(menu_separator().into_any_element());
                items.push(
                    super::menu_item("strip-new-space", "plus", "New Space", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            close(this);
                            this.new_space(window, cx);
                        }))
                        .into_any_element(),
                );
                items.push(
                    super::menu_item("strip-edit-space", "pencil", "Edit Space", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            close(this);
                            this.open_space_editor(window, cx);
                        }))
                        .into_any_element(),
                );
                // What the sidebar kept under the tabs.
                let extras: Vec<AnyElement> = [
                    self.render_sharing(cx),
                    self.render_media_controls(cx),
                    super::render_update_menu_row(),
                ]
                .into_iter()
                .flatten()
                .collect();
                if !extras.is_empty() {
                    items.push(menu_separator().into_any_element());
                    items.extend(extras);
                }
            }
            StripMenu::Folder(folder) => {
                let tabs = self.folder_tabs(folder);
                if tabs.is_empty() {
                    items.push(
                        div()
                            .px_2()
                            .py_1()
                            .text_sm()
                            .text_color(rgba(colors().text_faint))
                            .child("Nothing in this folder yet")
                            .into_any_element(),
                    );
                }
                for id in tabs {
                    let Some(tab) = self.tabs().iter().find(|tab| tab.id == id) else {
                        continue;
                    };
                    let on = self.shows_tab(id);
                    let color = rgba(if on { colors().text } else { colors().text_dim });
                    items.push(
                        strip_menu_row(
                            ElementId::NamedInteger("strip-folder-tab".into(), id),
                            SharedString::from(self.row_title(tab, cx)),
                            Self::render_tab_icon(tab, color.into()),
                            on,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            close(this);
                            this.activate(id, window, cx);
                            cx.notify();
                        }))
                        .on_mouse_down(
                            MouseButton::Middle,
                            cx.listener(move |this, _, window, cx| this.close_tab(id, window, cx)),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event, _, cx| {
                                this.strip_menu = None;
                                this.open_tab_menu(id, event, cx);
                            }),
                        )
                        .into_any_element(),
                    );
                }
            }
        }
        // From the strip it drops under it; the empty menu is where the
        // click was; the menu button's hangs from its right edge.
        let (position, anchor) = match menu {
            StripMenu::Empty => (at, gpui::Anchor::TopLeft),
            StripMenu::Settings => match self.settings_button.get() {
                Some(button) => (
                    button.bottom_right() + point(px(0.), px(4.)),
                    gpui::Anchor::TopRight,
                ),
                None => (at, gpui::Anchor::TopRight),
            },
            _ => (
                point(at.x, px(ADDRESS_TITLEBAR_HEIGHT)),
                gpui::Anchor::TopLeft,
            ),
        };
        let menu = menu_surface()
            .id("strip-menu")
            .role(Role::Menu)
            .occlude()
            .w(px(STRIP_MENU_WIDTH))
            .max_h(px(STRIP_MENU_MAX_HEIGHT))
            .overflow_y_scroll()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.strip_menu = None;
                cx.notify();
            }))
            .child(self.measure_menu())
            .children(items);
        Some(
            gpui::deferred(
                gpui::anchored()
                    .anchor(anchor)
                    .position(position)
                    .snap_to_window_with_margin(px(8.))
                    .child(menu),
            )
            .into_any_element(),
        )
    }

    /// A row for each space, the one showing lit; with `keys`, the shortcut
    /// to each of the first nine.
    fn space_rows(&self, keys: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        const SPACE_KEYS: [&str; 9] = [
            "Alt+1", "Alt+2", "Alt+3", "Alt+4", "Alt+5", "Alt+6", "Alt+7", "Alt+8", "Alt+9",
        ];
        let close = |this: &mut Self| this.strip_menu = None;
        self.spaces
            .iter()
            .enumerate()
            .map(|(index, space)| {
                let on = index == self.current;
                let name = space.name.trim();
                let name = if name.is_empty() { "Space" } else { name };
                let row = strip_menu_row(
                    ElementId::NamedInteger("strip-space-row".into(), index as u64),
                    SharedString::from(name.to_string()),
                    Self::render_space_icon(space, on),
                    on,
                );
                match SPACE_KEYS.get(index).filter(|_| keys) {
                    Some(keys) => with_keys(row, keys),
                    None => row,
                }
                .on_click(cx.listener(move |this, _, window, cx| {
                    close(this);
                    this.enter_space(index, None, window, cx);
                    cx.notify();
                }))
                .into_any_element()
            })
            .collect()
    }

    /// What the menu button offers, as the app menu of a browser would.
    fn settings_menu_items(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::actions::*;
        let mut items = vec![div()
            .px_2()
            .pt_1()
            .pb(px(2.))
            .text_xs()
            .text_color(rgba(colors().text_faint))
            .child("Spaces")
            .into_any_element()];
        items.extend(self.space_rows(true, cx));
        let row = |id: &'static str,
                   symbol: &'static str,
                   label: &'static str,
                   keys: Option<&'static str>,
                   action: Box<dyn gpui::Action>,
                   danger: bool,
                   cx: &mut Context<Self>| {
            let row = super::menu_item(id, symbol, label, danger);
            match keys {
                Some(keys) => with_keys(row, keys),
                None => row,
            }
            .on_click(cx.listener(move |this, _, window, cx| {
                this.strip_menu = None;
                cx.notify();
                window.dispatch_action(action.boxed_clone(), cx);
            }))
            .into_any_element()
        };
        items.extend([
            row(
                "gear-edit-space",
                "pencil",
                "Edit space",
                None,
                Box::new(EditSpace),
                false,
                cx,
            ),
            row(
                "gear-new-space",
                "plus",
                "New space",
                None,
                Box::new(NewSpace),
                false,
                cx,
            ),
            menu_separator().into_any_element(),
            row(
                "gear-new-tab",
                "plus",
                "New tab",
                Some("Ctrl+T"),
                Box::new(NewTab),
                false,
                cx,
            ),
            row(
                "gear-new-window",
                "layout-navbar",
                "New window",
                Some("Ctrl+N"),
                Box::new(NewWindow),
                false,
                cx,
            ),
            row(
                "gear-private",
                "eye-off",
                "New private window",
                Some("Ctrl+Shift+N"),
                Box::new(NewPrivateWindow),
                false,
                cx,
            ),
            menu_separator().into_any_element(),
            row(
                "gear-history",
                "history",
                "History",
                Some("Ctrl+H"),
                Box::new(ShowHistory),
                false,
                cx,
            ),
            row(
                "gear-extensions",
                "puzzle",
                "Extensions",
                None,
                Box::new(ManageExtensions),
                false,
                cx,
            ),
            row(
                "gear-downloads",
                "download",
                "Downloads",
                Some("Ctrl+J"),
                Box::new(ShowDownloads),
                false,
                cx,
            ),
            row(
                "gear-settings",
                "settings",
                "Settings",
                Some("Ctrl+,"),
                Box::new(ShowSettings),
                false,
                cx,
            ),
            row(
                "gear-feedback",
                "message-circle",
                "Send feedback",
                None,
                Box::new(SendFeedback),
                false,
                cx,
            ),
            menu_separator().into_any_element(),
            row(
                "gear-quit",
                "x",
                concat!("Quit ", crate::brand::short_name!()),
                Some("Ctrl+Shift+Q"),
                Box::new(Quit),
                true,
                cx,
            ),
        ]);
        items
    }


    fn empty_menu_items(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let close = |this: &mut Self| this.strip_menu = None;
        let in_sidebar = !self.tabs_on_top();
        let has_today = self.tabs().len() > self.pinned_count();
        let can_reopen = !self.recently_closed().is_empty();
        let layout = crate::settings::current().tab_layout.clone();
        let mut items: Vec<AnyElement> = vec![with_keys(
            super::menu_item("empty-new-tab", "plus", "New tab", false),
            "Ctrl+T",
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            close(this);
            this.open_command_bar(true, window, cx);
        }))
        .into_any_element()];
        // A new folder is named in its row, which only the sidebar has.
        if in_sidebar {
            items.push(
                super::menu_item("empty-new-folder", "folder-plus", "New folder", false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        close(this);
                        this.new_folder(None, window, cx);
                    }))
                    .into_any_element(),
            );
        }
        items.push(menu_separator().into_any_element());
        if has_today {
            items.push(
                super::menu_item("empty-clear", "trash", "Clear tabs", true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        close(this);
                        this.clear_unpinned(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        if can_reopen {
            items.push(
                with_keys(
                    super::menu_item("empty-reopen", "history", "Reopen closed tab", false),
                    "Ctrl+Shift+T",
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    close(this);
                    this.reopen_closed(0, window, cx);
                }))
                .into_any_element(),
            );
        }
        if in_sidebar && !self.space().tabs.iter().all(|tab| !tab.pinned) {
            let folded = self.space().pins_collapsed;
            items.push(
                super::menu_item(
                    "empty-fold",
                    "fold",
                    if folded {
                        "Unfold pinned tabs"
                    } else {
                        "Fold pinned tabs"
                    },
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    close(this);
                    this.toggle_pins_collapsed(cx);
                }))
                .into_any_element(),
            );
        }
        if has_today || can_reopen || in_sidebar {
            items.push(menu_separator().into_any_element());
        }
        items.push(
            div()
                .px_2()
                .pt_1()
                .pb(px(2.))
                .text_xs()
                .text_color(rgba(colors().text_faint))
                .child("Layout")
                .into_any_element(),
        );
        let choices: [(&'static str, &'static str, &'static str, &'static str); 3] = [
            (
                "empty-layout-sidebar",
                "layout-sidebar-left-expand",
                "Sidebar",
                "sidebar",
            ),
            (
                "empty-layout-docked",
                "layout-navbar",
                "Tabs on top",
                "docked",
            ),
            (
                "empty-layout-compact",
                "layout-navbar",
                "Compact tabs on top",
                "compact",
            ),
        ];
        for (id, symbol, label, value) in choices {
            let on = layout == value;
            items.push(
                super::menu_item(id, symbol, label, false)
                    .aria_selected(on)
                    .when(on, |row| {
                        row.child(div().flex_1())
                            .child(icon("check", rgba(colors().text_dim)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        close(this);
                        super::pages::set_setting("tab_layout", value.into(), cx);
                    }))
                    .into_any_element(),
            );
        }
        items
    }

    /// Roughly how wide each of Today's tabs is now, from the window's
    /// width: what decides whether a close button has room.
    fn strip_tab_width(&self, window_width: f32) -> f32 {
        let today = self.tabs().len() - self.pinned_count();
        let icons = self.pinned_count() + self.space().favorites.len();
        // The space's name, new tab, downloads, the menu button and the
        // window's buttons, and in Compact the address and the buttons beside it.
        let address = match self.address_in_strip() {
            true => STRIP_ADDRESS_WIDTH + 72.,
            false => 0.,
        };
        let chrome = 100. + 32. + 28. + 36. + 120. + 24. + address;
        let width = window_width - chrome - icons as f32 * (ICON_TAB_WIDTH + 2.);
        (width / today.max(1) as f32).min(TAB_MAX_WIDTH)
    }

    /// Makes an element of the strip a place tabs can be dragged to. It
    /// takes the slot's place once past the middle of it.
    fn strip_drop_zone<E: InteractiveElement>(
        element: E,
        slot: DropSlot,
        cx: &mut Context<Self>,
    ) -> E {
        element
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<DraggedTab>, _, cx| {
                    let (at, place) = (event.event.position, event.bounds);
                    if !place.contains(&at) {
                        return;
                    }
                    let dragged = event.drag(cx).id;
                    let across = (at.x - place.left()) / place.size.width;
                    let wanted = match slot {
                        DropSlot::Tab(target) => {
                            passes(this.index_of(dragged), this.index_of(target), across)
                        }
                        DropSlot::Favorite(target) => passes(
                            this.favorite_index(dragged),
                            this.favorite_index(target),
                            across,
                        ),
                        _ => true,
                    };
                    if wanted {
                        this.drag_tab_over(dragged, slot, cx);
                    }
                }),
            )
            .on_drop(cx.listener(|this, _: &DraggedTab, _, cx| this.end_tab_drag(cx)))
    }
}

/// A menu row with its keyboard shortcut at the right.
fn with_keys(row: Stateful<gpui::Div>, keys: &'static str) -> Stateful<gpui::Div> {
    row.child(div().flex_1()).child(
        div()
            .flex_shrink_0()
            .text_xs()
            .text_color(rgba(colors().text_faint))
            .child(keys),
    )
}

/// A row in a strip menu: a space or a tab, lit when it is the one showing.
fn strip_menu_row(
    id: ElementId,
    label: SharedString,
    lead: AnyElement,
    on: bool,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::MenuItem)
        .aria_label(label.clone())
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(10.))
        .h(px(30.))
        .pl_2()
        .pr_3()
        .rounded(px(8.))
        .text_sm()
        .cursor_pointer()
        .when(on, |row| row.bg(rgba(colors().glass_active)))
        .hover(|style| style.bg(rgba(colors().glass_hover)))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .size(px(16.))
                .items_center()
                .justify_center()
                .child(lead),
        )
        .child(div().flex_1().min_w_0().truncate().child(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_takes_anothers_place_once_past_its_middle() {
        // Coming from the left, it has to be over the right half.
        assert!(!passes(Some(1), Some(2), 0.3));
        assert!(passes(Some(1), Some(2), 0.7));
        // From the right, the left half.
        assert!(passes(Some(3), Some(2), 0.3));
        assert!(!passes(Some(3), Some(2), 0.7));
        // From another list, straight away.
        assert!(passes(None, Some(2), 0.1));
    }
}
