fn main() {
    // Declaring the app's commands lets capabilities grant them one by one. The LuCI windows need
    // remote IPC for save_download only; without this manifest they would inherit every command.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "list_devices",
                "save_device",
                "delete_device",
                "reorder_devices",
                "reboot_device",
                "probe_devices",
                "open_device",
                "is_desktop_app",
                "encode_device_list",
                "decode_device_list",
                "import_devices",
                "save_download",
                "set_download_labels",
                "set_text_zoom",
            ]),
        ),
    )
    .unwrap();
}
