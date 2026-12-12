//! ui_kit_gallery: every part of the interface kit (`nova_ui::widget`) at game
//! size, card by card in the order of the design page's kit section
//! (`tasks/20261126-124741/DESIGN-ui-overhaul.html#kit`), on realistic data
//! and the game's own icon masks (`nova_interface` `InterfaceIcons`).
//!
//! Static states the page draws at once (a hovered tab, a hovered row, a
//! focused field) are held on by the gallery, so one frame shows them all.
//!
//! Interactive run: `nix develop --command cargo run --example ui_kit_gallery`
//! (`S` flips the theme; a table head sorts on a click).
//! Capture both themes: `NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=target/kit nix develop
//! --command cargo run --example ui_kit_gallery --features debug` ->
//! `ui_kit_gallery-{phosphor,hardware}.png`, then exit.

use bevy::{picking::hover::Hovered, prelude::*, ui::InteractionDisabled, ui_widgets::Button};
use nova_gameplay::prelude::{ItemCategoryIcons, ItemCategoryType};
use nova_protocol::nova_interface::prelude::{init_interface_icons, InterfaceIcons};
use nova_ui::{
    prelude::*,
    theme::{base::base_ui_themes, UiColorType, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    widget::metrics::{GAP, GAP_L, GAP_S, TEXT_LABEL},
    NovaUiPlugin,
};

/// The window: the kit box of the design page at its two-column width.
const WINDOW: (u32, u32) = (1060, 1640);
/// The kit box's padding.
const KIT_PAD: f32 = 16.0;
/// The space between two cards in a row, and between two rows.
const KIT_COL_GAP: f32 = 20.0;
const KIT_ROW_GAP: f32 = 24.0;
/// The space between two groups of the top row.
const TOP_GAP: f32 = 12.0;

/// A part the gallery holds hovered, as the page draws it.
#[derive(Component)]
struct KitHover;

/// The amount field the gallery holds focused.
#[derive(Component)]
struct KitFocus;

/// The Ships table's columns: Ship, Job, State, Cargo, Fee, the row verb.
const SHIP_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Ship", ColumnWidthType::Share(1.52)).sortable(),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("State", ColumnWidthType::Share(1.0)),
    TableColumn::new("Cargo", ColumnWidthType::Share(1.0))
        .end()
        .sortable(),
    TableColumn::new("Fee", ColumnWidthType::Px(90.0))
        .end()
        .sortable(),
    TableColumn::new("", ColumnWidthType::Px(84.0)).end(),
];

/// The inventory table's columns: Item, Have, Weight, Price.
const ITEM_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("Have", ColumnWidthType::Px(56.0))
        .end()
        .sortable(),
    TableColumn::new("Weight", ColumnWidthType::Px(76.0))
        .end()
        .sortable(),
    TableColumn::new("Price", ColumnWidthType::Px(76.0))
        .end()
        .sortable(),
];

/// The empty Assigned table's columns.
const ASSIGNED_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Share(1.0)),
    TableColumn::new("Hand in at", ColumnWidthType::Share(1.0)),
    TableColumn::new("Reward", ColumnWidthType::Share(1.0)).end(),
];

/// The empty For hire table's columns.
const HIRE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Ship", ColumnWidthType::Share(1.0)),
    TableColumn::new("Offer", ColumnWidthType::Share(1.0)),
    TableColumn::new("Shift", ColumnWidthType::Share(1.0)).end(),
    TableColumn::new("Price", ColumnWidthType::Share(1.0)).end(),
];

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            resolution: WINDOW.into(),
            title: "nova_ui kit".into(),
            ..default()
        }),
        ..default()
    }));
    app.add_plugins(NovaUiPlugin);
    app.insert_resource(GameUiThemes(base_ui_themes()));
    app.init_resource::<ItemCategoryIcons>();
    app.add_systems(Startup, (init_interface_icons, setup).chain());
    app.add_systems(
        Update,
        (
            hold_hover,
            hold_focus,
            gate_short_confirms,
            toggle_theme_key,
        ),
    );
    #[cfg(feature = "debug")]
    {
        app.init_resource::<Capture>();
        app.add_systems(Update, drive_capture);
    }
    app.run()
}

/// Hold the page's hovered parts hovered: picking clears a hover no pointer
/// holds each frame, and this sets it again before the frame draws.
fn hold_hover(mut commands: Commands, q: Query<(Entity, &Hovered), With<KitHover>>) {
    for (entity, hovered) in &q {
        if !hovered.get() {
            commands.entity(entity).insert(Hovered(true));
        }
    }
}

/// Focus the credit amount's field once it exists, as the page draws it.
/// The row writes its amount into the field a frame after the spawn, so the
/// focus follows each write and its caret lands after the last digit.
fn hold_focus(
    mut commands: Commands,
    q_field: Query<(Entity, &TextFieldValue), (With<AmountField>, Changed<TextFieldValue>)>,
    q_parent: Query<&ChildOf>,
    q_focus: Query<(), With<KitFocus>>,
) {
    for (field, value) in &q_field {
        if q_parent
            .iter_ancestors(field)
            .any(|node| q_focus.contains(node))
        {
            commands
                .entity(field)
                .insert(TextFieldFocused::at_end(&value.0));
        }
    }
}

/// Disable a confirm verb whose amount is short, as a pane's gate does.
fn gate_short_confirms(
    mut commands: Commands,
    q_confirm: Query<(Entity, &ChildOf), Added<AmountConfirm>>,
    q_amount: Query<&Amount>,
) {
    for (confirm, row) in &q_confirm {
        if q_amount
            .get(row.parent())
            .is_ok_and(|amount| amount.is_short())
        {
            commands.entity(confirm).insert(InteractionDisabled);
        }
    }
}

/// Let a spawned part grow along its row: a select that takes the room a
/// verb leaves, a panel that fills its card.
fn grow(commands: &mut Commands, entity: Entity, width: Option<Val>) {
    commands
        .entity(entity)
        .queue(move |mut part: EntityWorldMut| {
            if let Some(mut node) = part.get_mut::<Node>() {
                match width {
                    Some(width) => node.width = width,
                    None => node.flex_grow = 1.0,
                }
            }
        });
}

/// `S` flips the theme.
fn toggle_theme_key(keys: Res<ButtonInput<KeyCode>>, mut selected: ResMut<SelectedUiTheme>) {
    if keys.just_pressed(KeyCode::KeyS) {
        let next = if selected.0 == PHOSPHOR_THEME_ID {
            HARDWARE_THEME_ID
        } else {
            PHOSPHOR_THEME_ID
        };
        *selected = SelectedUiTheme(next.to_string());
    }
}

fn setup(mut commands: Commands, asset_server: Res<AssetServer>, icons: Res<InterfaceIcons>) {
    commands.spawn(Camera2d);
    commands.insert_resource(UiFont(
        asset_server.load("fonts/SGr-IosevkaTerm-Medium.ttf"),
    ));
    commands
        .spawn((
            Name::new("Kit"),
            Node {
                width: percent(100),
                min_height: percent(100),
                display: Display::Grid,
                grid_template_columns: vec![GridTrack::flex(1.0), GridTrack::flex(1.0)],
                column_gap: px(KIT_COL_GAP),
                row_gap: px(KIT_ROW_GAP),
                padding: UiRect::all(px(KIT_PAD)),
                align_content: AlignContent::Start,
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::new(UiColorType::Background),
        ))
        .with_children(|kit| {
            card(kit, "Page head + tab row", "tab, tab_strip (changed: no title, no service tags)", true, top_row);
            card(kit, "Section head", "block_header + BlockHead slot", false, section_heads);
            card(kit, "Detail head + key values", "NEW detail_head, spawn_kv", false, detail_head_card);
            card(kit, "List row: normal, hover, selected", "list_row", false, list_rows);
            card(
                kit,
                "Data table: sortable heads, filters in the section head, hover, selected, muted, row action",
                "NEW data_table (rows are list_row paint)",
                true,
                ships_table,
            );
            card(kit, "Amount picker", "amount_row + verb_row (credits too)", false, amount_picker);
            card(kit, "Recipe card", "NEW recipe_card: one look for Catalogue Build, Repair, Craft, Production; Repair and Craft add the amount row with the confirm button at its right end", false, |c| {
                recipe_short(c, &icons)
            });
            card(kit, "Recipe card, running", "same card; a Production slot puts the recipe name and Stop in the row above it", false, |c| {
                recipe_running(c, &icons)
            });
            card(kit, "Tags and state chips", "tag (words), NEW state_chip (pip + word)", false, tags_and_chips);
            card(kit, "Buttons", "button: primary, default, hover, disabled, danger, row size", false, buttons);
            card(kit, "Inventory table", "data_table with item icon", false, |c| {
                inventory_table(c, &icons)
            });
            card(kit, "Empty state", "heads stay, count 0, no prose", false, empty_state);
            card(kit, "Detail panel", "NEW detail_panel: head, key values, sections, verbs at the bottom", false, detail_panel_card);
        });
}

/// One kit card: its caption (`title` amber upper case, `builder` dim), then
/// its content. A `wide` card spans both columns.
fn card(
    kit: &mut ChildSpawnerCommands,
    title: &str,
    builder: &str,
    wide: bool,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    kit.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(GAP),
        min_width: px(0),
        grid_column: if wide {
            GridPlacement::span(2)
        } else {
            GridPlacement::auto()
        },
        ..default()
    })
    .with_children(|c| {
        c.spawn((
            UiText,
            Text::new(title.to_uppercase()),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::Accent),
            children![(
                UiText,
                TextSpan::new(format!(" {builder}")),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextSecondary),
            )],
        ));
        content(c);
    });
}

/// A row of parts `gap` apart, held at its start.
fn parts_row(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(gap),
        row_gap: px(gap),
        ..default()
    }
}

/// A verb row: `gap` apart, held at its end.
fn verbs_row() -> Node {
    Node {
        justify_content: JustifyContent::FlexEnd,
        ..parts_row(GAP)
    }
}

/// A section: a column [`GAP`] apart.
fn section() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(GAP),
        min_width: px(0),
        ..default()
    }
}

/// A fixed spacer.
fn spacer(width: f32) -> Node {
    Node {
        width: px(width),
        flex_shrink: 0.0,
        ..default()
    }
}

fn top_row(c: &mut ChildSpawnerCommands) {
    c.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(GAP_S),
        min_width: px(900),
        ..default()
    })
    .with_children(|row| {
        row.spawn(tab_strip()).with_children(|strip| {
            for label in [
                "Map",
                "Hull",
                "Inventory",
                "Jobs",
                "Ships",
                "Stations",
                "Production",
            ] {
                let mut tab_e = strip.spawn(tab(label, false));
                match label {
                    "Inventory" => {
                        tab_e.insert(KitHover);
                    }
                    "Ships" => {
                        tab_e.insert(Selected);
                    }
                    _ => {}
                }
            }
        });
        row.spawn((
            Node {
                flex_grow: 1.0,
                height: px(1),
                margin: UiRect::horizontal(px(GAP)),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::TextMuted, 0.6),
        ));
        row.spawn(tag("Docked", UiColorType::TextSecondary));
        row.spawn(tag("SHOP", UiColorType::Text));
        row.spawn(spacer(TOP_GAP));
        row.spawn(value_unit("49,990,000", "cr"));
        row.spawn(spacer(TOP_GAP));
        row.spawn(key_chip("M"));
        row.spawn(dim_line("Next"));
        row.spawn(spacer(TOP_GAP));
        row.spawn(button(ButtonSpec::control("Close").key("Tab")));
    });
}

fn section_heads(c: &mut ChildSpawnerCommands) {
    c.spawn(section()).with_children(|sec| {
        sec.spawn(block_header("Inventory", "5 items"))
            .with_children(|head| {
                head.spawn(slot_node()).with_children(|slot| {
                    slot.spawn(Node {
                        width: px(120),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|cell| {
                        cell.spawn(bar(0.88, UiColorType::Text));
                    });
                    slot.spawn(dim_line("1.4 / 1.6 t"));
                });
            });
    });
    c.spawn(block()).with_children(|sec| {
        sec.spawn(block_header("Ships", "6")).with_children(|head| {
            head.spawn(slot_node()).with_children(|slot| {
                segmented(slot, &["All", "Mine", "Trade"], 0);
            });
        });
    });
}

/// A head slot the gallery fills: it stands after the header's own empty
/// [`BlockHead`], which a live pane finds by its marker, and holds its parts
/// at the right end the same way.
fn slot_node() -> Node {
    Node {
        flex_grow: 1.0,
        justify_content: JustifyContent::FlexEnd,
        align_items: AlignItems::Center,
        column_gap: px(GAP_S),
        ..default()
    }
}

/// A segmented control of `options`, `on` picked.
fn segmented(parent: &mut ChildSpawnerCommands, options: &[&str], on: usize) {
    parent.spawn(segmented_container()).with_children(|seg| {
        for (index, option) in options.iter().enumerate() {
            let mut e = seg.spawn(segmented_option_fit(option));
            if index == on {
                e.insert(Selected);
            }
        }
    });
}

fn detail_head_card(c: &mut ChildSpawnerCommands) {
    c.spawn(detail_head("Home Hauler", ""))
        .with_children(|head| {
            head.spawn(tag("Home", UiColorType::Nav));
            head.spawn(tag("Trade", UiColorType::Text));
            head.spawn(state_chip("Selling", StateChipType::Working));
        });
    c.spawn(Node {
        flex_direction: FlexDirection::Column,
        ..default()
    })
    .with_children(|kv| {
        spawn_kv(kv, "Hull", text("Racer, 38 m", TextRole::Value));
        spawn_kv(kv, "Where", value_unit("Sector 3, -1, 0", "12.4 km"));
        spawn_kv(kv, "Cargo", value_unit("100", "/ 400 kg"));
        spawn_kv(kv, "Fee per run", value_unit("152", "cr"));
    });
}

/// A list row's second line: runs of `(text, figure)`, figures in body ink.
fn row_line(runs: &[&[(&str, bool)]]) -> impl Bundle {
    let spans: Vec<Vec<(String, bool)>> = runs
        .iter()
        .map(|run| run.iter().map(|(t, b)| ((*t).to_string(), *b)).collect())
        .collect();
    (
        Node {
            flex_direction: FlexDirection::Row,
            column_gap: px(GAP_L),
            ..default()
        },
        Children::spawn(SpawnIter(spans.into_iter().map(|run| {
            (
                UiText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                Children::spawn(SpawnIter(run.into_iter().map(|(t, figure)| {
                    (
                        UiText,
                        TextSpan::new(t),
                        TextFont {
                            font_size: FontSize::Px(TEXT_LABEL),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(if figure {
                            UiColorType::TextBody
                        } else {
                            UiColorType::TextSecondary
                        }),
                    )
                }))),
            )
        }))),
    )
}

fn list_rows(c: &mut ChildSpawnerCommands) {
    c.spawn(Node {
        flex_direction: FlexDirection::Column,
        ..default()
    })
    .with_children(|list| {
        let rows: [(&str, &str, UiColorType, &[&[(&str, bool)]], u8); 3] = [
            (
                "SHOP",
                "Docked",
                UiColorType::TextSecondary,
                &[&[("Vel civilian", false)], &[("Trade Refit Craft", false)]],
                0,
            ),
            (
                "OUTPOST",
                "Owned",
                UiColorType::Nav,
                &[
                    &[("1", true), (" ship", false)],
                    &[("hold ", false), ("12%", true)],
                    &[("8,200", true), (" cr", false)],
                ],
                1,
            ),
            (
                "HOME",
                "Owned",
                UiColorType::Nav,
                &[
                    &[("4", true), (" ships", false)],
                    &[("hold ", false), ("89%", true)],
                    &[("50,000", true), (" cr", false)],
                ],
                2,
            ),
        ];
        for (name, word, tone, line, state) in rows {
            let mut row = list.spawn((list_row(), Button));
            match state {
                1 => {
                    row.insert(KitHover);
                }
                2 => {
                    row.insert(Selected);
                }
                _ => {}
            }
            row.with_children(|row| {
                row.spawn(Node {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    ..default()
                })
                .with_children(|col| {
                    col.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(GAP),
                        ..default()
                    })
                    .with_children(|l1| {
                        l1.spawn(text(name, TextRole::Value));
                        l1.spawn(Node {
                            margin: UiRect::left(Val::Auto),
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn(tag(word, tone));
                        });
                    });
                    col.spawn(row_line(line));
                });
            });
        }
    });
}

/// A table row's cell for `column` of `columns`.
fn cell_at(
    row: &mut ChildSpawnerCommands,
    columns: &'static [TableColumn],
    column: usize,
) -> Entity {
    row.spawn(table_cell(&columns[column])).id()
}

fn ships_table(c: &mut ChildSpawnerCommands) {
    c.spawn(section()).with_children(|sec| {
        sec.spawn(block_header("Ships", "4 of 6"))
            .with_children(|head| {
                head.spawn(slot_node()).with_children(|slot| {
                    slot.spawn(head_label("Station"));
                    slot.spawn(select_row(vec!["HOME".into()], 0, 10));
                    slot.spawn(head_label("Job"));
                    segmented(slot, &["All", "Trade", "Mine", "Patrol", "Idle"], 1);
                });
            });
        sec.spawn(data_table(SHIP_COLUMNS, Some(TableSort::ascending(0))))
            .with_children(|table| {
                type Row<'a> = (
                    &'a str,
                    &'a str,
                    StateChipType,
                    &'a str,
                    Option<(&'a str, &'a str)>,
                    Option<(&'a str, bool)>,
                    u8,
                );
                let rows: [Row; 4] = [
                    (
                        "Home Hauler",
                        "Trade",
                        StateChipType::Working,
                        "Selling",
                        Some(("100", "kg")),
                        Some(("152", false)),
                        2,
                    ),
                    (
                        "Home Hauler 2",
                        "Trade",
                        StateChipType::Waiting,
                        "Waiting",
                        Some(("0", "kg")),
                        Some(("152", false)),
                        1,
                    ),
                    (
                        "Home Trader",
                        "Trade",
                        StateChipType::Fault,
                        "Blocked",
                        Some(("0", "kg")),
                        Some(("310", true)),
                        0,
                    ),
                    (
                        "Old Barge",
                        "Trade",
                        StateChipType::Off,
                        "Lost",
                        None,
                        None,
                        3,
                    ),
                ];
                for (ship, job, state, word, cargo, fee, kind) in rows {
                    let mut row = table.spawn(table_row());
                    match kind {
                        1 => {
                            row.insert(KitHover);
                        }
                        2 => {
                            row.insert(Selected);
                        }
                        3 => {
                            row.insert(TableRow { muted: true });
                        }
                        _ => {}
                    }
                    row.with_children(|row| {
                        let cols = SHIP_COLUMNS;
                        let e = cell_at(row, cols, 0);
                        row.commands_mut()
                            .entity(e)
                            .with_child(cell_text(ship, CellInkType::Body));
                        let e = cell_at(row, cols, 1);
                        row.commands_mut()
                            .entity(e)
                            .with_child(cell_text(job, CellInkType::Body));
                        let e = cell_at(row, cols, 2);
                        row.commands_mut()
                            .entity(e)
                            .with_child(state_chip(word, state));
                        let e = cell_at(row, cols, 3);
                        match cargo {
                            Some((v, u)) => row.commands_mut().entity(e).with_child((
                                value_unit_toned(v, u, UiColorType::TextBody),
                                CellInkType::Body,
                            )),
                            None => row
                                .commands_mut()
                                .entity(e)
                                .with_child(cell_text("-", CellInkType::Body)),
                        };
                        let e = cell_at(row, cols, 4);
                        match fee {
                            Some((v, false)) => row.commands_mut().entity(e).with_child((
                                value_unit_toned(v, "cr", UiColorType::TextBody),
                                CellInkType::Body,
                            )),
                            Some((v, true)) => row
                                .commands_mut()
                                .entity(e)
                                .with_child(value_unit_toned(v, "cr", UiColorType::Danger)),
                            None => row
                                .commands_mut()
                                .entity(e)
                                .with_child(cell_text("-", CellInkType::Body)),
                        };
                        let e = cell_at(row, cols, 5);
                        if kind != 3 {
                            row.commands_mut()
                                .entity(e)
                                .with_child(button(ButtonSpec::row("Show")));
                        }
                    });
                }
            });
    });
}

fn amount_picker(c: &mut ChildSpawnerCommands) {
    c.spawn(section()).with_children(|sec| {
        sec.spawn(block_header("Credits", ""))
            .with_children(|head| {
                head.spawn(slot_node()).with_children(|slot| {
                    slot.spawn(head_label("Station"));
                    slot.spawn(value_unit("50,000", "cr"));
                });
            });
        sec.spawn(amount_row(AmountSpec::new("KitCreditIn").without_top()))
            .insert((
                Amount {
                    value: 12_500,
                    min: 0,
                    max: 50_000,
                },
                KitFocus,
            ));
        sec.spawn(verbs_row()).with_children(|row| {
            row.spawn((
                dim_line("You 49,990,000 cr"),
                Node {
                    margin: UiRect::right(Val::Auto),
                    ..default()
                },
            ));
            row.spawn(button(ButtonSpec::control("In")));
            row.spawn(button(ButtonSpec::control("Out")));
        });
        sec.spawn(amount_row(AmountSpec::new("KitCreditOut").without_top()))
            .insert(Amount {
                value: 80_000,
                min: 0,
                max: 80_000,
            });
        sec.spawn(verbs_row()).with_children(|row| {
            row.spawn((
                dim_line("Station "),
                Node {
                    margin: UiRect::right(Val::Auto),
                    ..default()
                },
                children![(
                    UiText,
                    TextSpan::new("50,000 cr"),
                    TextFont {
                        font_size: FontSize::Px(TEXT_LABEL),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Danger),
                )],
            ));
            row.spawn(button(ButtonSpec::control("In")));
            row.spawn((button(ButtonSpec::control("Out")), InteractionDisabled));
        });
    });
}

/// A need of `count` per run of `name`, of `category`, with `have` held.
fn need(
    icons: &InterfaceIcons,
    name: &str,
    category: ItemCategoryType,
    need: u32,
    have: u32,
) -> RecipeNeed {
    RecipeNeed {
        name: name.to_string(),
        icon: icons.item_categories.icon(category),
        tone: category.tone(),
        need,
        tally: RecipeTallyType::Have(have),
        bought: false,
        card: None,
    }
}

fn recipe_short(c: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    c.spawn(section()).with_children(|sec| {
        sec.spawn(block_header("Craft", "Steel"))
            .with_children(|head| {
                head.spawn(slot_node()).with_children(|slot| {
                    slot.spawn(tag("Station", UiColorType::TextSecondary));
                    slot.spawn(text_toned(
                        "8 cr",
                        TextRole::Body,
                        UiColorType::TextSecondary,
                    ));
                });
            });
        sec.spawn(recipe_card(RecipeSpec {
            needs: vec![
                need(icons, "Iron plate", ItemCategoryType::Material, 2, 60),
                need(icons, "Graphite", ItemCategoryType::Material, 1, 0),
            ],
            over: "12 s".to_string(),
            under: String::new(),
            progress: None,
            out_label: Some("Makes"),
            outs: vec![RecipeOut::count(
                "Steel",
                icons.item_categories.icon(ItemCategoryType::Material),
                ItemCategoryType::Material.tone(),
                1,
            )],
        }));
        sec.spawn(amount_row(
            AmountSpec::new("KitCraft").confirm(ButtonSpec::control("Craft")),
        ))
        .insert(Amount {
            value: 1,
            min: 1,
            max: 0,
        });
    });
}

fn recipe_running(c: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    c.spawn(section()).with_children(|sec| {
        sec.spawn(block_header("Recipe", "Slot 1"))
            .with_children(|head| {
                head.spawn(slot_node()).with_children(|slot| {
                    slot.spawn(state_chip("Running", StateChipType::Working));
                });
            });
        sec.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            ..default()
        })
        .with_children(|row| {
            let pick = row.spawn(select(vec!["Steel".into()], 0, 10)).id();
            grow(&mut row.commands(), pick, None);
            row.spawn(button(ButtonSpec::control("Stop")));
        });
        sec.spawn(recipe_card(RecipeSpec {
            needs: vec![
                need(icons, "Iron plate", ItemCategoryType::Material, 2, 60),
                need(icons, "Graphite", ItemCategoryType::Material, 1, 20),
            ],
            over: "5 s".to_string(),
            under: "of 12 s".to_string(),
            progress: Some(0.6),
            out_label: Some("Makes"),
            outs: vec![RecipeOut::count(
                "Steel",
                icons.item_categories.icon(ItemCategoryType::Material),
                ItemCategoryType::Material.tone(),
                1,
            )],
        }));
    });
}

fn tags_and_chips(c: &mut ChildSpawnerCommands) {
    c.spawn(parts_row(GAP)).with_children(|row| {
        row.spawn(tag("Trade", UiColorType::Text));
        row.spawn(tag("Owned", UiColorType::Nav));
        row.spawn(tag("Docked", UiColorType::TextSecondary));
        row.spawn(tag("Hired", UiColorType::Accent));
        row.spawn(tag("Enemy", UiColorType::Danger));
    });
    c.spawn(parts_row(GAP)).with_children(|row| {
        row.spawn(state_chip("Mining", StateChipType::Working));
        row.spawn(state_chip("Waiting", StateChipType::Waiting));
        row.spawn(state_chip("Damaged", StateChipType::Fault));
        row.spawn(state_chip("Blocked", StateChipType::Fault));
        row.spawn(state_chip("Following", StateChipType::Nav));
        row.spawn(state_chip("Idle", StateChipType::Off));
    });
    c.spawn(dim_line(
        "A tag names what a thing is. A chip names what it does now.",
    ));
}

fn buttons(c: &mut ChildSpawnerCommands) {
    c.spawn(parts_row(GAP)).with_children(|row| {
        row.spawn(button(ButtonSpec::control("Make").primary()));
        row.spawn(button(ButtonSpec::control("Show on map")));
        row.spawn((button(ButtonSpec::control("Hover")), KitHover));
        row.spawn((button(ButtonSpec::control("Sell")), InteractionDisabled));
        row.spawn(button(ButtonSpec::control("Delete").danger()));
        row.spawn(button(ButtonSpec::row("Max")));
    });
    c.spawn(parts_row(GAP)).with_children(|row| {
        segmented(row, &["Items", "Craft"], 0);
        row.spawn(select(vec!["Dock at".into()], 0, 10));
        row.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            height: px(24),
            ..default()
        })
        .with_children(|chk| {
            chk.spawn(checkbox(true));
            chk.spawn(text("Repeat", TextRole::Value));
        });
        row.spawn(Node {
            width: px(64),
            ..default()
        })
        .with_children(|field| {
            field.spawn(text_field(TextFieldSpec::new("20").max_chars(5).tool()));
        });
        row.spawn(key_chip("Tab"));
    });
}

fn inventory_table(c: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    c.spawn(data_table(ITEM_COLUMNS, Some(TableSort::ascending(0))))
        .with_children(|table| {
            let rows = [
                ("Iron ore", ItemCategoryType::Raw, "60", "600", "46", false),
                (
                    "Hull plate",
                    ItemCategoryType::Repair,
                    "4",
                    "200",
                    "120",
                    true,
                ),
                ("PDC round", ItemCategoryType::Ammo, "400", "80", "2", false),
                ("Rations", ItemCategoryType::Food, "12", "24", "15", false),
            ];
            for (name, category, have, weight, price, picked) in rows {
                let mut row = table.spawn(table_row());
                if picked {
                    row.insert(Selected);
                }
                row.with_children(|row| {
                    let cols = ITEM_COLUMNS;
                    let e = cell_at(row, cols, 0);
                    row.commands_mut().entity(e).with_children(|cell| {
                        cell.spawn(cell_icon(
                            icons.item_categories.icon(category),
                            category.tone(),
                        ));
                        cell.spawn(cell_text(name, CellInkType::Body));
                    });
                    let e = cell_at(row, cols, 1);
                    row.commands_mut()
                        .entity(e)
                        .with_child(cell_text(have, CellInkType::Body));
                    let e = cell_at(row, cols, 2);
                    row.commands_mut().entity(e).with_child((
                        value_unit_toned(weight, "kg", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                    let e = cell_at(row, cols, 3);
                    row.commands_mut().entity(e).with_child((
                        value_unit_toned(price, "cr", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                });
            }
        });
}

fn empty_state(c: &mut ChildSpawnerCommands) {
    c.spawn(section()).with_children(|sec| {
        sec.spawn(block_header("Assigned", "0"));
        sec.spawn(data_table(ASSIGNED_COLUMNS, None));
    });
    c.spawn(block()).with_children(|sec| {
        sec.spawn(block_header("For hire", "0"));
        sec.spawn(data_table(HIRE_COLUMNS, None));
    });
}

fn detail_panel_card(c: &mut ChildSpawnerCommands) {
    let panel = c.spawn(detail_panel(Overflow::visible())).id();
    // The page's kit card draws the panel at the card's width.
    grow(&mut c.commands(), panel, Some(percent(100)));
    c.commands_mut().entity(panel).with_children(|panel| {
        panel
            .spawn(detail_head("Iron ore", ""))
            .with_children(|head| {
                head.spawn(tag("Raw", UiColorType::TextSecondary));
            });
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|kv| {
                spawn_kv(kv, "Each", value_unit("10", "kg"));
                spawn_kv(
                    kv,
                    "SHOP pays",
                    (
                        text("46", TextRole::Value),
                        children![
                            unit_span("cr"),
                            (
                                UiText,
                                TextSpan::new(" +15%"),
                                TextFont {
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::TextSecondary),
                            )
                        ],
                    ),
                );
            });
        panel.spawn(block()).with_children(|sec| {
            sec.spawn(block_header("Sell", ""));
            sec.spawn(amount_row(AmountSpec::new("KitSell")))
                .insert(Amount {
                    value: 20,
                    min: 1,
                    max: 60,
                });
            sec.spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|kv| {
                spawn_kv(kv, "You get", value_unit("920", "cr"));
            });
        });
        panel.spawn(detail_verbs()).with_children(|verbs| {
            verbs.spawn(button(ButtonSpec::control("Store")));
            verbs.spawn(button(ButtonSpec::control("Sell 920 cr").primary()));
        });
    });
}

#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct Capture {
    stage: u32,
    wait: u32,
    /// A shot whose PNG is still being written: the machine holds until
    /// `CaptureLog` acks it, so the exit never cuts a write.
    pending: Option<String>,
}

/// Shoot the phosphor frame, flip to hardware, shoot it, exit.
#[cfg(feature = "debug")]
fn drive_capture(
    mut commands: Commands,
    mut cap: ResMut<Capture>,
    mut selected: ResMut<SelectedUiTheme>,
    mut exit: MessageWriter<AppExit>,
    log: Option<Res<nova_protocol::prelude::CaptureLog>>,
) {
    if !nova_protocol::prelude::capturing() {
        return;
    }
    if cap.wait > 0 {
        cap.wait -= 1;
        return;
    }
    if let Some(shot) = cap.pending.clone() {
        if !log.is_some_and(|log| log.wrote(&shot)) {
            return;
        }
        cap.pending = None;
    }
    let shoot = |name: &'static str, commands: &mut Commands| {
        commands.queue(move |world: &mut World| {
            nova_protocol::prelude::capture_window(world, name);
            info!("ui_kit_gallery capture: {name}");
        });
    };
    match cap.stage {
        0 => {
            cap.stage = 1;
            cap.wait = 60;
        }
        1 => {
            shoot("ui_kit_gallery-phosphor.png", &mut commands);
            cap.pending = Some("ui_kit_gallery-phosphor.png".to_string());
            cap.stage = 2;
        }
        2 => {
            *selected = SelectedUiTheme(HARDWARE_THEME_ID.to_string());
            cap.stage = 3;
            cap.wait = 60;
        }
        3 => {
            shoot("ui_kit_gallery-hardware.png", &mut commands);
            cap.pending = Some("ui_kit_gallery-hardware.png".to_string());
            cap.stage = 4;
        }
        _ => {
            exit.write(AppExit::Success);
        }
    }
}
