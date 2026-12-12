import { invoke } from "@tauri-apps/api/core";
import type { Device, DeviceStatus } from "./types";

export const listDevices = () => invoke<Device[]>("list_devices");

export const saveDevice = (device: Device) =>
  invoke<Device[]>("save_device", { device });

export const deleteDevice = (id: string) =>
  invoke<Device[]>("delete_device", { id });

/** Persists the order produced by dragging */
export const reorderDevices = (ids: string[]) =>
  invoke<Device[]>("reorder_devices", { ids });

export const openDevice = (device: Device, multiWindow: boolean) =>
  invoke<void>("open_device", { device, multiWindow });

/** Whether this is the desktop build (controls the multi-window setting) */
export const isDesktopApp = () => invoke<boolean>("is_desktop_app");

/** Reboots a device remotely (logs into LuCI, then ubus system.reboot) */
export const rebootDevice = (device: Device) =>
  invoke<void>("reboot_device", { device });

/** Probes every device for status and system info in parallel */
export const probeDevices = () => invoke<DeviceStatus[]>("probe_devices");

/** Turns the list into the one-line text the export box shows; sealed when a passphrase is given */
export const encodeDeviceList = (json: string, password: string) =>
  invoke<string>("encode_device_list", { json, password });

/** Reads exported text back into devices, undoing the seal when it carries one */
export const decodeDeviceList = (text: string, password: string) =>
  invoke<Device[]>("decode_device_list", { text, password });

/** Replaces the whole stored list with the decoded one, and returns what was saved */
export const importDevices = (devices: Device[]) =>
  invoke<Device[]>("import_devices", { devices });

/** Keeps LuCI download toasts in the current interface language */
export const setDownloadLabels = (labels: {
  working: string;
  saved: string;
  failed: string;
}) => invoke<void>("set_download_labels", { labels });

/** Display zoom in percent, applied to every app and LuCI webview */
export const setZoom = (zoom: number) => invoke<void>("set_text_zoom", { zoom });
