//! Shared UI theme and widgets for the Nova Protocol game.
//!
//! One source of truth for the in-game UI look (menu, editor, HUD chrome).
//! `theme` holds the moddable UI-THEME stack - the authored RON format, the
//! resolver, the two themes the base mod ships, and
//! [`ActiveUiTheme`](theme::ActiveUiTheme), the complete paint table every
//! widget reads; `units` holds the player-facing distance/speed formatting
//! policy; `widget` holds the themed button + selection machinery and small
//! layout helpers; `cinematic` holds the bars and the entrance motion of the
//! intro card and the outcome screen; `hud` holds the flight-HUD chip language (chrome projected
//! over the world); `font` holds the shared UI typeface handle preloaded at
//! startup; `status_bar` holds the top-right metrics bar; `input_mode` holds
//! the one arbiter that decides who owns the keyboard; `layer` holds the
//! stacking order every full-screen modal is placed in.

#![warn(missing_docs)]

use bevy::prelude::*;

pub mod cinematic;
pub mod font;
pub mod hud;
pub mod icon_mask;
pub mod input_mode;
pub mod layer;
pub mod screen;
pub mod status_bar;
pub mod theme;
pub mod units;
pub mod widget;

/// Everything `nova_ui` needs running in an app: the theme resolver, the
/// themed-widget observers and reconcilers, the shared font router, and the
/// status bar driver.
///
/// It is app-global rather than per-screen - doubled observers would write
/// every colour twice per interaction - so the several plugins that use themed
/// widgets (menu, editor, gameplay) each add it only when it is absent:
///
/// ```rust
/// # use bevy::prelude::*;
/// # use nova_ui::NovaUiPlugin;
/// # fn build(app: &mut App) {
/// if !app.is_plugin_added::<NovaUiPlugin>() {
///     app.add_plugins(NovaUiPlugin);
/// }
/// # }
/// ```
pub struct NovaUiPlugin;

impl Plugin for NovaUiPlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaUiPlugin: build");

        theme::registry::build(app);
        cinematic::build(app);
        font::build(app);
        input_mode::build(app);
        hud::build(app);
        widget::build(app);
        status_bar::build(app);
        screen::build(app);
    }
}

/// Glob-import surface: `use nova_ui::prelude::*` brings the [`theme`] stack
/// (the live [`ActiveUiTheme`](theme::ActiveUiTheme) and the semantic
/// [`UiColorType`](theme::UiColorType) / [`UiMetric`](theme::UiMetric) names screens
/// ask it for), the [`units`] formatters and the
/// themed widgets and the layout kit ([`button`](widget::button),
/// [`ThemedButton`](widget::ThemedButton), [`metrics`](widget::metrics), [`Selected`](widget::Selected), ...)
/// into scope, plus the [`screen`] composition helpers and the [`status_bar`]
/// names the composition root spawns.
///
/// Each module owns its own `prelude`, so publishing a new name is a one-file
/// edit rather than an edit here as well.
pub mod prelude {
    pub use crate::{
        cinematic::prelude::*, font::prelude::*, hud::prelude::*, input_mode::prelude::*,
        layer::prelude::*, screen::prelude::*, status_bar::prelude::*, theme, theme::prelude::*,
        units, widget::prelude::*,
    };
}
