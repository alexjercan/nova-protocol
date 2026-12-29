use bevy::prelude::*;
use nova_assets::{
    persist::{load_from, save_to},
    storage::NativeStorage,
};
use nova_gameplay::prelude::GraphicsBudget;
use nova_input::prelude::{MousePath, MouseSensitivity};
use nova_sound::prelude::MasterVolume;

use crate::settings_store::{
    GraphicsPresetSetting, PersistedSettings, SettingsStoreAccess, SettingsStorePlugin, KEY,
    SETTINGS_SAVE_DEBOUNCE_FRAMES,
};

fn settings_app(access: SettingsStoreAccess, root: &std::path::Path) -> App {
    save_to(
        &NativeStorage::at(root),
        KEY,
        &PersistedSettings {
            master_volume: 0.42,
            mouse_look_sensitivity: MousePath::Look.range().raw(300.0),
            graphics_quality: GraphicsPresetSetting::Low,
            ..Default::default()
        },
    );
    let mut app = App::new();
    app.add_plugins(SettingsStorePlugin {
        access,
        root: Some(root.to_path_buf()),
    });
    app.update();
    app
}

fn assert_volume_edit_is_not_saved(mut app: App, root: &std::path::Path) {
    app.world_mut().insert_resource(MasterVolume(0.99));
    for _ in 0..SETTINGS_SAVE_DEBOUNCE_FRAMES + 2 {
        app.update();
    }
    app.world_mut().write_message(AppExit::Success);
    app.update();

    let saved: PersistedSettings =
        load_from(&NativeStorage::at(root), KEY).expect("the original settings file still exists");
    assert!((saved.master_volume - 0.42).abs() < 1e-6);
}

#[test]
fn an_inert_store_neither_loads_nor_saves() {
    let dir = tempfile::tempdir().unwrap();
    let app = settings_app(SettingsStoreAccess::Inert, dir.path());

    assert_eq!(
        *app.world().resource::<MouseSensitivity>(),
        MouseSensitivity::default()
    );
    assert_eq!(
        *app.world().resource::<GraphicsBudget>(),
        GraphicsBudget::default()
    );
    assert_volume_edit_is_not_saved(app, dir.path());
}

#[test]
fn a_reading_store_never_writes_what_the_app_changes() {
    let dir = tempfile::tempdir().unwrap();
    let app = settings_app(SettingsStoreAccess::Read, dir.path());

    assert!((app.world().resource::<MasterVolume>().0 - 0.42).abs() < 1e-6);
    assert_volume_edit_is_not_saved(app, dir.path());
}
