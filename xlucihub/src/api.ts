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
