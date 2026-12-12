export interface Device {
  id: string;
  name: string;
  host: string;
  port: number;
  scheme: "http" | "https";
  username: string;
  password: string;
  authMode: "luci" | "none";
  /** When off: no polling, no LuCI; records without the field count as enabled */
  enabled: boolean;
}

export function createEmptyDevice(): Device {
  return {
    id: crypto.randomUUID(),
    name: "",
    host: "",
    port: 80,
    scheme: "http",
    username: "root",
    password: "",
    authMode: "luci",
    enabled: true,
  };
}

export function deviceAddress(device: Device): string {
  const defaultPort = device.scheme === "https" ? 443 : 80;
  const host = device.port === defaultPort ? device.host : `${device.host}:${device.port}`;
  return `${device.scheme}://${host}`;
}

/** Address shown at the top right of a card (scheme and default port omitted) */
export function deviceHostPort(device: Device): string {
  const defaultPort = device.scheme === "https" ? 443 : 80;
  return device.port === defaultPort ? device.host : `${device.host}:${device.port}`;
}

/** Per-device status returned by the probe_devices command */
export interface DeviceStatus {
  id: string;
  online: boolean;
  model?: string | null;
  release?: string | null;
  uptimeSecs?: number | null;
  memUsed?: number | null;
  memTotal?: number | null;
  /** Why an online device showed no system info */
  detail?: string | null;
}

type Translate = (key: string, params?: Record<string, string | number>) => string;

/**
 * Uptime in the reader's language.
 *
 * The units live in the translation rather than being appended here, because the
 * shape differs: Chinese writes "3 天 4 小时" where English writes "3d 4h". The
 * translator is passed in instead of imported so this file stays free of the
 * interface dictionary.
 */
export function formatUptime(seconds: number | null | undefined, t: Translate): string {
  if (!seconds || seconds <= 0) return "—";
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days > 0) return t("uptimeDays", { days, hours });
  if (hours > 0) return t("uptimeHours", { hours, minutes });
  return t("uptimeMinutes", { minutes });
}

export function formatMemory(used?: number | null, total?: number | null): string {
  if (!used || !total) return "—";
  const mb = (bytes: number) => Math.round(bytes / 1048576);
  const percent = Math.round((used / total) * 100);
  return `${mb(used)} / ${mb(total)} MB · ${percent}%`;
}
