//! Shared themed widgets, painted from the live [`ActiveUiTheme`] - whichever
//! theme the enabled mods declared and the player selected.
//!
//! The heart is the [`ThemedButton`] (`button`): one click + colour model for
//! every screen (menu, editor, HUD chrome). Small chrome helpers (`chrome`)
//! render the rest.
//!
//! NO factory here takes paint, and none reads the theme: every widget spawns
//! UNPAINTED carrying a marker, and its reconciler is the single paint path.
//! That is what lets a theme change reach what is already on screen, and it is
//! also why a caller never threads a look through a hundred spawn sites.
//!
//! Every reconciler runs `.after(UiThemeSystems)`, so a selection change
//! resolves and repaints in ONE frame rather than flashing the old theme.
//!
//! The slider track is the odd family out: a theme chooses between a segmented
//! block-meter and a solid fill, which are different widgets rather than
//! different colours, so it REBUILDS its children where the others repaint.
//!
//! One family per module - `button`, `layout` (the metrics scale, text roles,
//! rows, blocks, tags, gates and the amount row), `panel`, `list_row`, `table`
//! (the data table), `detail` (the detail panel), `recipe` (the recipe card),
//! `state_chip`, `tile_row` (the main menu's entry), `time_bar` (the time-left bar), `slider`, `segmented`,
//! `chrome`, `tooltip`, `tabs`, `tree`, `popup`, `select`, `cascade`,
//! `list_editor`, `icon_button`, `narrow` (the narrow layout) - all re-exported here, with the shared
//! [`DoubleClick`] detector (`double_click`), so `widget::<item>` paths are
//! unchanged. [`NovaUiPlugin`](crate::NovaUiPlugin) wires every family's
//! observers and reconcilers.

/// Glob-import surface for the themed widgets: the button family and its
/// selection machinery, the panel/list-row/segmented/slider families, and the
/// small layout helpers.
pub mod prelude {
    pub use super::{
        action_row, amount_row, bar, block, block_header, button, button_on_setting, button_stack,
        card, cascade_item, cell, cell_icon, cell_text, cell_title, checkbox, checkbox_glyph, chip,
        chip_bar, close_popups, control_row, data_table, detail_head, detail_panel, detail_sub,
        detail_verbs, dim_line, divider, ellipsis_cell, group_stack, head_label, icon_button,
        icon_image_button, icon_verb, image_well, key_chip, list_add, list_count, list_editor,
        list_entry_row, list_picker, list_remove, list_row, list_row_colors, list_row_figures,
        list_row_lines, list_row_title, metrics, page_panel, page_split, panel, panel_head,
        panel_head_fixed, panel_head_tag, panel_header, panel_node, panel_paint, panel_radius,
        pay_line, pay_verbs, popup_icon_row, popup_row, preview_frame, recipe_card,
        recipe_need_tiles, recipe_plan, recipe_plan_need, ring_clip_margin, search_cascade,
        section_heading, segmented, segmented_container, segmented_container_wrapping,
        segmented_option, segmented_option_fit, select, select_icons, select_option_name,
        select_row, separator, slider_meter_color, slider_track, spawn_block, spawn_block_header,
        spawn_cascade, spawn_fact, spawn_figure_note, spawn_item_head, spawn_item_presentation,
        spawn_kv, spawn_kv_slot, spawn_popup, stat, stat_row, state_chip, swatch, tab, tab_padding,
        tab_strip, table_cell, table_row, table_rows, tag, text, text_field, text_toned, tile_row,
        time_bar, time_bar_slim, time_left_text, toggle, tool_list_row, tooltip_frame, tree_keep,
        tree_row, ui_width, unit_span, value_unit, value_unit_toned, verb_row, Amount,
        AmountChanged, AmountConfirm, AmountDetentCrossed, AmountField, AmountMax, AmountSlider,
        AmountSpec, AmountTop, Bar, BarFill, BlockCount, BlockHead, BlockTitle, ButtonCueMute,
        ButtonCueType, ButtonLabel, ButtonSizeType, ButtonSpec, ButtonValue, ButtonVariant,
        CascadeEntry, CascadeHeightType, CascadeItem, CascadeMenu, CascadeNav, CascadeRow,
        CascadeRowBundle, CascadeSearch, CellInkType, ColumnAlignType, ColumnNarrowType,
        ColumnWidthType, DataTable, DetailName, DetailSub, DoubleClick, EllipsisTooltip,
        FigureNote, GateTagOf, IconButtonArmed, IconButtonGlyph, IconButtonImage, IconButtonType,
        ImageWellIcon, ImageWellPicture, ImageWellType, ItemFact, ItemHeadSpec, KeyChip,
        KeyChipLabel, ListChoice, ListEditor, ListEntryAdded, ListEntryCounted, ListEntryPicked,
        ListEntryRemoved, ListRow, ListRowTags, NarrowFitType, NoteRun, PanelHeadTag,
        PanelHeadTitle, PanelHeadType, PopupPanel, PopupRoot, PopupRow, RecipeArrow,
        RecipeArrowOver, RecipeArrowUnder, RecipeNeed, RecipeNeedTile, RecipeOut, RecipeOutTile,
        RecipePlanColumns, RecipePlanCount, RecipePlanCredit, RecipePlanLine, RecipePlanOutputType,
        RecipePlanStep, RecipeSpec, RecipeTallyType, RowAlign, SegmentedSkin, Select,
        SelectChanged, SelectDimmed, SelectIcon, SelectIcons, SelectLabel, SelectLabelIcon,
        Selected, Short, SliderBlock, SliderFill, SliderTrack, StateChip, StateChipLabel,
        StateChipType, TabLabel, TableColumn, TableHead, TableHeadCell, TableRow, TableSort,
        TableSortChanged, TextField, TextFieldError, TextFieldFocused, TextFieldSpec,
        TextFieldSubmitted, TextFieldSystems, TextFieldValue, TextRole, ThemedBorder, ThemedButton,
        ThemedCheckbox, ThemedFill, ThemedImageTint, ThemedMeterTrack, ThemedPanel,
        ThemedPanelHead, ThemedRadius, ThemedRoleBorder, ThemedRoleFill, ThemedSeparator,
        ThemedSurface, ThemedSwatch, ThemedTag, ThemedText, ThemedTextShadow, ThemedToggle,
        TileRowSizeType, TileRowSpec, TileRowType, TimeBar, TimeBarFigure, Tooltip, TooltipBlock,
        TooltipCard, TooltipPanel, TooltipRow, TooltipSheet, TreeCaret, TreeRowSpec, UiPaintType,
        UiSurfaceType, UiText, VerbGate, BACK_GLYPH, BESIDE_MIN_W, CHECK_GLYPH, CLOSE_GLYPH,
        DOUBLE_CLICK_SECS, ICON_BUTTON_PX, LIST_PANEL_W, POPUP_ICON_PX, TABLE_ICON_PX,
    };
}

mod button;
mod cascade;
mod chrome;
mod detail;
mod double_click;
mod icon_button;
mod layout;
mod list_editor;
mod list_row;
mod narrow;
mod panel;
mod popup;
mod recipe;
mod segmented;
mod select;
mod slider;
mod state_chip;
mod table;
mod tabs;
mod text_field;
mod tile_row;
mod time_bar;
mod tooltip;
mod tree;

use bevy::{
    input::keyboard::KeyboardInput,
    picking::hover::Hovered,
    prelude::*,
    text::FontSource,
    ui::{InteractionDisabled, Pressed},
};
pub use button::*;
pub use cascade::*;
pub use chrome::*;
pub use detail::*;
pub use double_click::*;
pub use icon_button::*;
pub use layout::*;
pub use list_editor::*;
pub use list_row::*;
pub use narrow::*;
pub use panel::*;
pub use popup::*;
pub use recipe::*;
pub use segmented::*;
pub use select::*;
pub use slider::*;
pub use state_chip::*;
pub use table::*;
pub use tabs::*;
pub use text_field::*;
pub use tile_row::*;
pub use time_bar::*;
pub use tooltip::*;
pub use tree::*;

use self::{
    button::{
        button_on_interaction, plain_button_on_interaction, reconcile_button_themes,
        reconcile_key_chips,
    },
    cascade::{
        a_cascade_claims_the_keyboard, cascade_hover, cascade_keys, open_cascade_row,
        place_cascade_columns, sync_cascade_search, sync_cascades,
    },
    chrome::{
        reconcile_checkboxes, reconcile_role_paint, reconcile_separators, reconcile_swatches,
        reconcile_themed_images, reconcile_themed_nodes, reconcile_themed_text,
        reconcile_themed_text_shadows, reconcile_toggles,
    },
    icon_button::paint_icon_buttons,
    layout::{
        amount_max_pressed, amount_wheel, apply_short_tone, apply_verb_gates, fit_well_pictures,
        reconcile_tags, sync_amount_rows, sync_bars,
    },
    list_editor::submit_list_counts,
    list_row::{list_row_on_interaction, reconcile_list_row_themes},
    narrow::fit_narrow_parts,
    panel::{reconcile_panel_head_themes, reconcile_panel_themes},
    popup::{close_popup_on_press, close_popup_on_row, place_popups},
    recipe::sync_recipe_arrows,
    segmented::reconcile_segmented_themes,
    select::{open_select, paint_selects, pick_select_option},
    slider::{reconcile_slider_track_themes, sync_slider_tracks},
    state_chip::reconcile_state_chips,
    table::{sync_table_heads, sync_table_row_ink, table_head_pressed},
    text_field::{
        one_field_holds_the_focus, paint_text_fields, text_field_keyboard, text_field_on_pointer,
    },
    tile_row::paint_tile_rows,
    time_bar::sync_time_bars,
    tooltip::{
        place_tooltips, reconcile_tooltip_frames, spawn_card_panel, spawn_sheet_panel,
        spawn_tooltip_panel, sync_ellipsis_tooltips, sync_tooltip_cards, sync_tooltip_sheets,
        sync_tooltips,
    },
};
use crate::{font::UiFont, theme::UiThemeSystems};

/// The kit's state reconcilers ([`VerbGate`], [`Short`], [`amount_row`],
/// [`bar`], [`time_bar`], [`data_table`], [`recipe_card`]). Order a system
/// that writes those components before this set to see the result in the
/// same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WidgetSystems;

/// Marks the currently-active button within a `ButtonValue<T>` selection group.
#[derive(Component)]
pub struct Selected;

/// Marks any text span whose face should route through [`UiFont`] (Iosevka
/// Term). `apply_ui_font` fills the handle once the resource exists.
#[derive(Component)]
pub struct UiText;

/// Wire the button colour observers, the theme reconcilers and the font router.
pub(crate) fn build(app: &mut App) {
    app.add_message::<KeyboardInput>();
    app.add_message::<bevy::window::WindowEvent>();
    app.add_message::<TextFieldSubmitted>();

    // Hover is a fact of every button, not a choice of the spawn site: a
    // button built without it took no hover paint and no hover cue.
    app.register_required_components::<bevy::ui_widgets::Button, Hovered>();

    app.add_observer(button_on_interaction::<Add<Pressed>>)
        .add_observer(button_on_interaction::<Remove<Pressed>>)
        .add_observer(button_on_interaction::<Add<InteractionDisabled>>)
        .add_observer(button_on_interaction::<Remove<InteractionDisabled>>)
        .add_observer(button_on_interaction::<Insert<Hovered>>)
        .add_observer(button_on_interaction::<Add<Selected>>)
        .add_observer(button_on_interaction::<Remove<Selected>>)
        .add_observer(plain_button_on_interaction::<Add<Pressed>>)
        .add_observer(plain_button_on_interaction::<Remove<Pressed>>)
        .add_observer(plain_button_on_interaction::<Add<InteractionDisabled>>)
        .add_observer(plain_button_on_interaction::<Remove<InteractionDisabled>>)
        .add_observer(plain_button_on_interaction::<Insert<Hovered>>);

    // Bevy's own commit of a dragged slider onto its `SliderValue`. It belongs
    // beside the track that SHOWS that value: every caller of `slider_track`
    // needs it, and two callers registering it would run it twice per drag.
    app.add_observer(bevy::ui_widgets::slider_self_update);

    app.add_observer(list_row_on_interaction::<Insert<Hovered>>)
        .add_observer(list_row_on_interaction::<Add<Selected>>)
        .add_observer(list_row_on_interaction::<Remove<Selected>>)
        .add_observer(text_field_on_pointer)
        .add_observer(spawn_tooltip_panel)
        .add_observer(spawn_card_panel)
        .add_observer(spawn_sheet_panel)
        .add_observer(close_popup_on_row)
        .add_observer(close_popup_on_press)
        .add_observer(open_cascade_row)
        .add_observer(open_select)
        .add_observer(pick_select_option)
        .add_observer(amount_max_pressed)
        .add_observer(amount_wheel)
        .add_observer(table_head_pressed);

    app.add_systems(
        Update,
        (
            reconcile_button_themes,
            reconcile_key_chips,
            reconcile_list_row_themes,
            reconcile_panel_themes,
            reconcile_panel_head_themes,
            reconcile_segmented_themes,
            reconcile_themed_text,
            reconcile_themed_text_shadows,
            reconcile_themed_images,
            reconcile_themed_nodes,
            reconcile_separators,
            reconcile_tags,
            reconcile_checkboxes,
            reconcile_swatches,
            reconcile_toggles,
            sync_tooltips,
            place_popups,
            // The rebuild first, then the value onto its new children. The
            // explicit edge auto-inserts an `ApplyDeferred`
            // (`ScheduleBuildSettings::auto_insert_apply_deferred`, default
            // true), so the respawned children are VISIBLE to the value system
            // this same frame.
            reconcile_slider_track_themes,
            sync_slider_tracks.after(reconcile_slider_track_themes),
            (
                one_field_holds_the_focus.before(text_field_keyboard),
                // Every frame, never behind a run condition: a reader that
                // skips frames keeps its place and types old keys later. The
                // mode check is inside.
                text_field_keyboard,
                paint_text_fields,
            )
                .in_set(TextFieldSystems),
        )
            // The theme resolves first: a reconciler that ran BEFORE it painted
            // the outgoing theme, so every selection change showed one stale
            // frame.
            .after(UiThemeSystems),
    );
    // The pointer, the search and the keys move a cascading menu's nav, then
    // its columns follow it. The keys come after the field's own, so a close
    // lands after the field lets go of the caret.
    app.add_systems(
        Update,
        (
            cascade_hover,
            sync_cascade_search,
            cascade_keys,
            sync_cascades,
            place_cascade_columns,
        )
            .chain()
            .after(TextFieldSystems)
            .after(UiThemeSystems),
    );
    app.add_systems(Update, submit_list_counts.after(TextFieldSystems));
    // After every spawn of the frame, before its layout.
    app.add_systems(
        PostUpdate,
        fit_narrow_parts.before(bevy::ui::UiSystems::Layout),
    );
    // The kit's state reconcilers: a gate, a short value, an amount row, a
    // bar, a time-left bar, a table's sort and row ink, a recipe's run, a
    // well's picture cut. Each writes only what changed. A time-left bar
    // writes its bar and figure ink before those two move them. They run
    // before the theme reconcilers' tuple reads the text colour a `Short`
    // moved and the `InteractionDisabled` a gate set, so a gated verb paints
    // in one frame.
    app.add_systems(
        Update,
        (
            apply_verb_gates,
            apply_short_tone,
            // Read typed values before either paint system reads the amount row.
            sync_amount_rows
                .after(text_field_keyboard)
                .before(paint_text_fields)
                .before(apply_short_tone),
            sync_time_bars.before(sync_bars).before(sync_table_row_ink),
            sync_bars,
            sync_table_heads,
            sync_table_row_ink,
            sync_recipe_arrows,
            fit_well_pictures,
        )
            .in_set(WidgetSystems)
            .after(UiThemeSystems),
    );
    app.configure_sets(
        Update,
        WidgetSystems
            .before(reconcile_themed_text)
            .before(reconcile_themed_nodes),
    );
    // Beside the reconcilers' tuple, which is at the tuple size limit.
    app.add_systems(
        Update,
        (
            reconcile_state_chips,
            reconcile_role_paint,
            reconcile_tooltip_frames,
            paint_selects,
            sync_ellipsis_tooltips,
        )
            .after(UiThemeSystems),
    );
    // Before every reconciler a card's parts need, so a card draws painted on
    // its first frame.
    app.add_systems(
        Update,
        (sync_tooltip_cards, sync_tooltip_sheets)
            .after(UiThemeSystems)
            .before(WidgetSystems)
            .before(reconcile_themed_images)
            .before(reconcile_role_paint),
    );
    app.add_systems(
        PostUpdate,
        place_tooltips
            .after(bevy::ui::UiSystems::Layout)
            .before(bevy::ui::UiSystems::PostLayout),
    );
    // Every frame and outside the reconcilers' tuple: hover, press and focus
    // move it as well as the theme, and it writes only what changed.
    app.add_systems(
        Update,
        (paint_icon_buttons, paint_tile_rows).after(UiThemeSystems),
    );
    app.add_systems(
        PreUpdate,
        a_cascade_claims_the_keyboard.before(crate::input_mode::InputModeSystems),
    );
    // Route the font BEFORE UI text is measured/laid out (PostUpdate,
    // before `UiSystems::Content`), not in Update - a `UiText` spawned this
    // frame would otherwise render one frame in the larger default face before
    // Iosevka applies (the "text gets bigger for a split second" flash on any
    // respawn).
    app.add_systems(
        PostUpdate,
        apply_ui_font.before(bevy::ui::UiSystems::Content),
    );
}

/// Route every [`UiText`] span through the shared [`UiFont`] (Iosevka Term) once
/// the resource exists: on the resource landing, set every span; afterwards, set
/// each newly spawned span. A headless rig with no `UiFont` keeps the engine
/// default font.
fn apply_ui_font(
    font: Option<Res<UiFont>>,
    added: Query<Entity, Added<UiText>>,
    mut all: Query<&mut TextFont, With<UiText>>,
) {
    let Some(font) = font else {
        return;
    };
    if font.is_changed() {
        let handle = font.handle();
        for mut tf in &mut all {
            tf.font = FontSource::Handle(handle.clone());
        }
    } else {
        for entity in &added {
            if let Ok(mut tf) = all.get_mut(entity) {
                tf.font = FontSource::Handle(font.handle());
            }
        }
    }
}
