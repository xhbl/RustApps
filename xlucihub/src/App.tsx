import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { decodeDeviceList, deleteDevice, encodeDeviceList, importDevices, isDesktopApp, listDevices, openDevice, probeDevices, rebootDevice, reorderDevices, saveDevice } from "./api";
import { DeviceForm } from "./components/DeviceForm";
import { LogoIcon, PlusIcon, ChevronDownIcon } from "./components/Icons";
import { Modal } from "./components/Modal";
import { describeTransferError } from "./deviceTransfer";
import type { Lang } from "./i18n";
import { useSettings } from "./settings";
import { useDeviceDrag } from "./useDeviceDrag";
import {
  createEmptyDevice,
  deviceHostPort,
  formatMemory,
  formatUptime,
  type Device,
  type DeviceStatus,
} from "./types";
import "./App.css";

/** How often every enabled device is re-checked while the window is visible */
const STATUS_INTERVAL_MS = 60_000;

interface FormState {
  device: Device;
  isEditing: boolean;
}

// Banners are one-shot feedback: they hide on a timer, and repeated text restarts it.
function useTimedMessage(timeoutMs: number) {
  const [message, setMessageState] = useState("");
  const [seq, setSeq] = useState(0);

  const setMessage = useCallback((next: string) => {
    setMessageState(next);
    setSeq((value) => value + 1);
  }, []);

  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(() => setMessageState(""), timeoutMs);
    return () => window.clearTimeout(timer);
  }, [message, seq, timeoutMs]);

  return [message, setMessage] as const;
}

function App() {
  const {
    t,
    showDisabled,
    setShowDisabled,
    showUnconnected,
    setShowUnconnected,
    multiWindow,
    setMultiWindow,
    language,
    setLanguage,
    zoom,
    setZoom,
  } = useSettings();
  const [devices, setDevices] = useState<Device[]>([]);
  const [statuses, setStatuses] = useState<Record<string, DeviceStatus>>({});
  const [probing, setProbing] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useTimedMessage(12000);
  const [form, setForm] = useState<FormState | null>(null);
  const [pendingDelete, setPendingDelete] = useState<Device | null>(null);
  const [pendingReboot, setPendingReboot] = useState<Device | null>(null);
  const [rebootingId, setRebootingId] = useState<string | null>(null);
  const [notice, setNotice] = useTimedMessage(6000);
  const [openingId, setOpeningId] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [version, setVersion] = useState("1.0.8");
  const [desktop, setDesktop] = useState(false);
  const settingsRef = useRef<HTMLDivElement>(null);

  // Export/import of the device list: one modal doing either job, plus the confirm step that
  // import needs because it replaces everything. `password` seals the export, and unlocks an
  // import that was sealed.
  const [transfer, setTransfer] = useState<{ mode: "export" | "import"; text: string; password: string; error: string } | null>(null);
  const [pendingImport, setPendingImport] = useState<Device[] | null>(null);
  const transferRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    getVersion().then(setVersion).catch(() => setVersion("1.0.5"));
    isDesktopApp().then(setDesktop).catch(() => setDesktop(false));
  }, []);

  // The window title follows the UI language. Both the native setTitle and document.title are written,
  // covering the different sources per platform; setTitle fails on mobile and is swallowed, document.title is harmless.
  // Only the main window is affected; LuCI device windows keep the device name.
  const appTitle = t("appTitle");
  useEffect(() => {
    document.title = appTitle;
    getCurrentWindow()
      .setTitle(appTitle)
      .catch(() => {});
  }, [appTitle]);

  // Close the settings panel on an outside click or Esc
  useEffect(() => {
    if (!settingsOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!settingsRef.current?.contains(event.target as Node)) setSettingsOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setSettingsOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [settingsOpen]);

  // Action rows start collapsed and only one card stays open (accordion)
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const toggleActions = useCallback((id: string) => {
    setExpandedId((current) => (current === id ? null : id));
  }, []);

  // On mobile the page is replaced when navigating to LuCI and may be restored from cache on return;
  // a visibility event resets the "opening" state so the button never stays stuck.
  useEffect(() => {
    const resetOnVisible = () => {
      if (document.visibilityState === "visible") setOpeningId(null);
    };
    document.addEventListener("visibilitychange", resetOnVisible);
    return () => document.removeEventListener("visibilitychange", resetOnVisible);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const result = await listDevices();
      setDevices(result);
      setError("");
    } catch (err) {
      setError(t("errorLoad", { msg: String(err) }));
    } finally {
      setLoading(false);
    }
  }, [setError, t]);

  // Probe status and system info. A failure leaves the list intact, just without status.
  // Disabled devices are filtered out on the Rust side, so they are never contacted.
  // `silent` is the timer's probe: it must not turn the footer button into "checking".
  const probingRef = useRef(false);
  const probe = useCallback(async (silent = false) => {
    // A slow device can still be answering when the next tick fires; one probe at a time.
    if (probingRef.current) return;
    probingRef.current = true;
    if (!silent) setProbing(true);
    try {
      const list = await probeDevices();
      const map: Record<string, DeviceStatus> = {};
      for (const item of list) map[item.id] = item;
      setStatuses(map);
    } catch {
      setStatuses({});
    } finally {
      probingRef.current = false;
      if (!silent) setProbing(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (devices.length > 0) void probe();
  }, [devices, probe]);

  // Status is re-checked on a timer, so a router that drops off the network shows up without
  // pressing Refresh. Only while the window is visible: a phone in a pocket has nobody to read the
  // result, and probing would just drain its battery. Coming back to the app probes at once rather
  // than waiting for the next tick.
  useEffect(() => {
    if (devices.length === 0) return;
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void probe(true);
    }, STATUS_INTERVAL_MS);
    const onVisible = () => {
      if (document.visibilityState === "visible") void probe(true);
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [devices.length, probe]);

  const handleSave = async (device: Device) => {
    try {
      const result = await saveDevice(device);
      setDevices(result);
      setForm(null);
      setError("");
    } catch (err) {
      setError(t("errorSave", { msg: String(err) }));
    }
  };

  const handleDelete = async () => {
    if (!pendingDelete) return;
    try {
      const result = await deleteDevice(pendingDelete.id);
      setDevices(result);
      setPendingDelete(null);
      setError("");
    } catch (err) {
      setError(t("errorDelete", { msg: String(err) }));
    }
  };

  const handleOpen = async (device: Device) => {
    // Disabled devices: card, name and address do not open LuCI
    if (device.enabled === false) return;
    setOpeningId(device.id);
    try {
      await openDevice(device, multiWindow);
      setError("");
    } catch (err) {
      setError(t("errorOpen", { msg: String(err) }));
    } finally {
      setOpeningId(null);
    }
  };

  // The Enable action flips the flag only, saves, then probes the device
  const handleEnable = async (device: Device) => {
    try {
      const result = await saveDevice({ ...device, enabled: true });
      setDevices(result);
      setExpandedId(null);
      setNotice(t("noticeEnabled", { name: device.name }));
      setError("");
    } catch (err) {
      setError(t("errorEnable", { msg: String(err) }));
    }
  };

  const handleReboot = async () => {
    if (!pendingReboot) return;
    const target = pendingReboot;
    setRebootingId(target.id);
    try {
      await rebootDevice(target);
      setNotice(t("noticeReboot", { name: target.name }));
      setError("");
      setPendingReboot(null);
      // Probe once more later so the dot can show the device going offline
      window.setTimeout(() => void probe(), 2000);
    } catch (err) {
      setError(t("errorReboot", { msg: String(err) }));
      setPendingReboot(null);
    } finally {
      setRebootingId(null);
    }
  };

  const startAdd = () => setForm({ device: createEmptyDevice(), isEditing: false });
  const startEdit = (device: Device) => setForm({ device: { ...device }, isEditing: true });

  // ---------- Export / import ----------
  // The list is turned into text by the backend, which also seals it when a passphrase is set.
  const exportTimer = useRef<number | null>(null);

  const openExport = () => {
    setSettingsOpen(false);
    setTransfer({ mode: "export", text: "", password: "", error: "" });
    void encodeDeviceList(JSON.stringify(devices), "")
      .then((text) => {
        setTransfer((current) => (current?.mode === "export" && current.password === "" ? { ...current, text } : current));
      })
      .catch((err) => setError(t("errorExport", { msg: describeTransferError(err, t) })));
  };

  // A passphrase change re-seals the list. Typing is debounced so a word does not cost a call
  // per key; an empty field stays plain text.
  const changeExportPassword = (password: string) => {
    setTransfer((current) => (current ? { ...current, password } : current));
    if (exportTimer.current !== null) window.clearTimeout(exportTimer.current);
    exportTimer.current = window.setTimeout(() => {
      void encodeDeviceList(JSON.stringify(devices), password)
        .then((text) => {
          setTransfer((current) => (current?.mode === "export" && current.password === password ? { ...current, text } : current));
        })
        .catch((err) => setError(t("errorExport", { msg: describeTransferError(err, t) })));
    }, 350);
  };

  const openImport = () => {
    setSettingsOpen(false);
    setTransfer({ mode: "import", text: "", password: "", error: "" });
  };

  const copyExport = async () => {
    const text = transfer?.text ?? "";
    try {
      await navigator.clipboard.writeText(text);
      setNotice(t("copied"));
    } catch {
      // No clipboard permission (or no secure context): fall back to selecting the text so a
      // manual copy is one keystroke away.
      try {
        transferRef.current?.select();
        document.execCommand("copy");
        setNotice(t("copied"));
      } catch {
        setError(t("copyFailed"));
      }
    }
  };

  const applyImport = async (list: Device[]) => {
    try {
      const result = await importDevices(list);
      setDevices(result);
      setStatuses({});
      setPendingImport(null);
      setTransfer(null);
      setError("");
      setNotice(t("noticeImported", { count: result.length }));
    } catch (err) {
      setPendingImport(null);
      setError(t("errorImport", { msg: describeTransferError(err, t) }));
    }
  };

  const submitImport = async () => {
    if (!transfer) return;
    let list: Device[];
    try {
      list = await decodeDeviceList(transfer.text, transfer.password);
    } catch (err) {
      setTransfer({ ...transfer, error: describeTransferError(err, t) });
      return;
    }
    // Replacing an empty list needs no confirmation; replacing real devices does.
    if (devices.length === 0) {
      void applyImport(list);
    } else {
      setPendingImport(list);
      setTransfer(null);
    }
  };

  // The two hide switches combine: disabled devices, and unconnected ones (probed and offline; still-checking devices stay).
  // A device hidden as unconnected comes back once it answers again, so cards keep following status updates.
  const visibleDevices = devices.filter((device) => {
    if (!showDisabled && device.enabled === false) return false;
    if (!showUnconnected) {
      const status = statuses[device.id];
      if (status && !status.online) return false;
    }
    return true;
  });
  const hiddenCount = devices.length - visibleDevices.length;

  const mergeHiddenDevices = (visible: Device[]): Device[] => {
    if (visible.length === devices.length) return visible;
    const byId = new Map(visible.map((device) => [device.id, device]));
    return devices.map((device) => byId.get(device.id) ?? device);
  };

  // Card: click anywhere to open LuCI, long-press to drag it to a new position
  const { cardProps, cardDragClass } = useDeviceDrag({
    devices: visibleDevices,
    onOpen: (device) => void handleOpen(device),
    onReorder: (next) => {
      const merged = mergeHiddenDevices(next);
      setDevices(merged);
      reorderDevices(merged.map((item) => item.id)).catch((err) => {
        setError(t("errorReorder", { msg: String(err) }));
      });
    },
    onDragStart: () => setExpandedId(null),
  });

  const dotClass = (status?: DeviceStatus) =>
    !status ? "checking" : status.online ? "online" : "offline";

  const onlineCount = visibleDevices.filter((item) => statuses[item.id]?.online).length;
  const footerStatus = devices.some((item) => statuses[item.id])
    ? t("footerOnline", { count: onlineCount })
    : t("footerChecking");

  return (
    <div className="app">
      <header className="topbar">
        <div className="topbar-side" ref={settingsRef}>
          <button
            className="app-logo logo-button"
            onClick={() => setSettingsOpen((open) => !open)}
            aria-label={t("settings")}
            aria-expanded={settingsOpen}
          >
            <LogoIcon />
          </button>
          {settingsOpen && (
            <div className="settings-panel" role="dialog" aria-label={t("settings")}>
              <dl className="settings-list">
                <div className="settings-row">
                  <dt>{t("programName")}</dt>
                  <dd>XLuciHub</dd>
                </div>
                <div className="settings-row">
                  <dt>{t("version")}</dt>
                  <dd className="mono">{version}</dd>
                </div>
                <div className="settings-row">
                  <dt>{t("showDisabled")}</dt>
                  <dd>
                    <label className="enable-toggle compact">
                      <input
                        type="checkbox"
                        checked={showDisabled}
                        onChange={(event) => setShowDisabled(event.target.checked)}
                      />
                      <span className="switch" aria-hidden="true" />
                    </label>
                  </dd>
                </div>
                <div className="settings-row">
                  <dt>{t("showUnconnected")}</dt>
                  <dd>
                    <label className="enable-toggle compact">
                      <input
                        type="checkbox"
                        checked={showUnconnected}
                        onChange={(event) => setShowUnconnected(event.target.checked)}
                      />
                      <span className="switch" aria-hidden="true" />
                    </label>
                  </dd>
                </div>
                {desktop && (
                  <div className="settings-row">
                    <dt>{t("multiWindow")}</dt>
                    <dd>
                      <label className="enable-toggle compact">
                        <input
                          type="checkbox"
                          checked={multiWindow}
                          onChange={(event) => setMultiWindow(event.target.checked)}
                        />
                        <span className="switch" aria-hidden="true" />
                      </label>
                    </dd>
                  </div>
                )}
                <div className="settings-row">
                  <dt>{t("deviceData")}</dt>
                  <dd className="settings-buttons">
                    <button className="button secondary small" onClick={openExport}>{t("exportDevices")}</button>
                    <button className="button secondary small" onClick={openImport}>{t("importDevices")}</button>
                  </dd>
                </div>
                <div className="settings-row zoom-row">
                  <dt>{t("displayZoom")}</dt>
                  <dd>
                    <div className="zoom-control">
                      <input
                        type="range"
                        min={100}
                        max={150}
                        step={5}
                        value={zoom}
                        onChange={(event) => setZoom(Number(event.target.value))}
                        aria-label={t("displayZoom")}
                      />
                      <span className="zoom-value">{zoom}%</span>
                    </div>
                  </dd>
                </div>
                <div className="settings-row">
                  <dt>{t("language")}</dt>
                  <dd>
                    <select
                      className="settings-select"
                      value={language}
                      onChange={(event) => setLanguage(event.target.value as Lang)}
                      aria-label={t("language")}
                    >
                      <option value="auto">{t("langAuto")}</option>
                      <option value="zh-CN">{t("langZh")}</option>
                      <option value="en">{t("langEn")}</option>
                    </select>
                  </dd>
                </div>
              </dl>
            </div>
          )}
        </div>
        <h1 className="topbar-title">{t("appTitle")}</h1>
        <div className="topbar-side end">
          <button className="nav-button" onClick={startAdd} aria-label={t("addDevice")} title={t("addDevice")}>
            <PlusIcon />
          </button>
        </div>
      </header>

      <main className="content">
        <div className="banner-stack">
          {error && (
            <div className="error-banner" role="alert">
              <span>{error}</span>
              <button className="icon-button" onClick={() => setError("")} aria-label={t("closeHint")}>×</button>
            </div>
          )}

          {notice && (
            <div className="notice-banner" role="status">
              <span>{notice}</span>
              <button className="icon-button" onClick={() => setNotice("")} aria-label={t("closeHint")}>×</button>
            </div>
          )}
        </div>

        {loading ? (
          <div className="state-panel">{t("loading")}</div>
        ) : devices.length === 0 ? (
          <div className="empty-state">
            <div className="empty-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5">
                <rect x="3" y="4" width="18" height="7" rx="2" />
                <rect x="3" y="13" width="18" height="7" rx="2" />
                <circle cx="7" cy="7.5" r="1" fill="currentColor" stroke="none" />
                <circle cx="7" cy="16.5" r="1" fill="currentColor" stroke="none" />
              </svg>
            </div>
            <h2>{t("emptyTitle")}</h2>
            <p>{t("emptyDesc")}</p>
            <button className="button primary" onClick={startAdd}>{t("addDevice")}</button>
          </div>
        ) : visibleDevices.length === 0 ? (
          <div className="state-panel">{t("allHidden")}</div>
        ) : (
          <div className="device-grid">
            {visibleDevices.map((device) => {
              const status = statuses[device.id];
              const disabled = device.enabled === false;
              const hasInfo = Boolean(status?.model || status?.release);
              const dragClass = cardDragClass(device.id);
              return (
                <article
                  className={`device-card${expandedId === device.id ? " expanded" : ""}${
                    dragClass ? ` ${dragClass}` : ""
                  }`}
                  key={device.id}
                  {...cardProps(device)}
                >
                  <div className="card-head">
                    <span
                      className={`status-dot ${disabled ? "disabled" : dotClass(status)}`}
                      title={disabled ? t("notEnabled") : status ? (status.online ? t("statusOnline") : t("statusOffline")) : t("statusChecking")}
                      aria-hidden="true"
                    />
                    <button
                      type="button"
                      className="card-name card-link"
                      onClick={() => void handleOpen(device)}
                      disabled={openingId === device.id}
                      aria-disabled={disabled || undefined}
                      title={disabled ? t("deviceNotEnabled") : t("openDevice", { name: device.name })}
                    >
                      {device.name}
                    </button>
                    {device.authMode === "none" && <span className="badge manual">{t("manualLogin")}</span>}
                    <button
                      type="button"
                      className="card-address card-link mono"
                      onClick={() => void handleOpen(device)}
                      disabled={openingId === device.id}
                      aria-disabled={disabled || undefined}
                      title={disabled ? t("deviceNotEnabled") : t("openAddress", { host: deviceHostPort(device) })}
                    >
                      {deviceHostPort(device)}
                    </button>
                    <button
                      type="button"
                      className="card-toggle"
                      onClick={() => toggleActions(device.id)}
                      aria-expanded={expandedId === device.id}
                      aria-label={expandedId === device.id ? t("collapseActions") : t("expandActions")}
                    >
                      <ChevronDownIcon />
                    </button>
                  </div>

                  {disabled ? (
                    <p className="card-offline muted">{t("notEnabled")}</p>
                  ) : status && !status.online ? (
                    <p className="card-offline">{status.detail || t("unreachable")}</p>
                  ) : hasInfo ? (
                    <dl className="card-info">
                      <div>
                        <dt>{t("infoModel")}</dt>
                        <dd title={status?.model ?? ""}>{status?.model || "—"}</dd>
                      </div>
                      <div>
                        <dt>{t("infoRelease")}</dt>
                        <dd title={status?.release ?? ""}>{status?.release || "—"}</dd>
                      </div>
                      <div>
                        <dt>{t("infoUptime")}</dt>
                        <dd>{formatUptime(status?.uptimeSecs, t)}</dd>
                      </div>
                      <div>
                        <dt>{t("infoMemory")}</dt>
                        <dd>{formatMemory(status?.memUsed, status?.memTotal)}</dd>
                      </div>
                    </dl>
                  ) : (
                    <p className="card-offline muted">
                      {probing ? t("checkingStatus") : status?.detail || t("noInfo")}
                    </p>
                  )}

                  <div className="card-actions-wrap">
                    <div className="card-actions">
                      {disabled ? (
                        <button
                          className="button ghost"
                          onClick={() => void handleEnable(device)}
                        >
                          {t("enable")}
                        </button>
                      ) : (
                        <button
                          className="button ghost"
                          onClick={() => setPendingReboot(device)}
                          disabled={rebootingId === device.id}
                        >
                          {rebootingId === device.id ? t("rebooting") : t("reboot")}
                        </button>
                      )}
                      <button className="button ghost" onClick={() => startEdit(device)}>{t("edit")}</button>
                      <button className="button danger-ghost" onClick={() => setPendingDelete(device)}>{t("delete")}</button>
                    </div>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </main>

      <footer className="footer">
        <span className="footer-text">
          {`${t("footerPrefix", { count: visibleDevices.length })} · ${footerStatus}`}
          {hiddenCount > 0 && <span className="footer-hidden">{t("hiddenSuffix", { count: hiddenCount })}</span>}
        </span>
        {devices.length > 0 && (
          <button className="footer-refresh" onClick={() => void probe()} disabled={probing}>
            {probing ? t("footerChecking") : t("refreshStatus")}
          </button>
        )}
      </footer>

      {form && (
        <DeviceForm
          initial={form.device}
          isEditing={form.isEditing}
          onSave={(device) => void handleSave(device)}
          onCancel={() => setForm(null)}
        />
      )}

      {transfer && (
        <Modal className="transfer-modal" onClose={() => setTransfer(null)}>
          <h2>{t(transfer.mode === "export" ? "exportTitle" : "importTitle")}</h2>
          <p>{t(transfer.mode === "export" ? "exportHint" : "importHint")}</p>
          <input
            className="transfer-password"
            type="password"
            value={transfer.password}
            placeholder={t(transfer.mode === "export" ? "passphraseOptional" : "passphrase")}
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => {
              if (transfer.mode === "export") changeExportPassword(event.target.value);
              else setTransfer({ ...transfer, password: event.target.value, error: "" });
            }}
          />
          <textarea
            ref={transferRef}
            className="transfer-text"
            value={transfer.text}
            readOnly={transfer.mode === "export"}
            spellCheck={false}
            placeholder={transfer.mode === "import" ? t("importPlaceholder") : undefined}
            onChange={(event) => setTransfer({ ...transfer, text: event.target.value, error: "" })}
            // Selecting on focus makes "copy by hand" the fallback the hint talks about
            onFocus={(event) => {
              if (transfer.mode === "export") event.currentTarget.select();
            }}
          />
          {transfer.error && <p className="transfer-error">{transfer.error}</p>}
          <div className="modal-footer">
            <button className="button secondary" onClick={() => setTransfer(null)}>{t("close")}</button>
            {transfer.mode === "export" ? (
              <button className="button primary" disabled={!transfer.text} onClick={() => void copyExport()}>{t("copy")}</button>
            ) : (
              <button className="button primary" onClick={() => void submitImport()}>{t("importAction")}</button>
            )}
          </div>
        </Modal>
      )}

      {pendingImport && (
        <Modal className="confirm-modal" onClose={() => setPendingImport(null)}>
          <h2>{t("importConfirmTitle")}</h2>
          <p>{t("importConfirmDesc", { current: devices.length, incoming: pendingImport.length })}</p>
          <div className="modal-footer">
            <button className="button secondary" onClick={() => setPendingImport(null)}>{t("cancel")}</button>
            <button className="button danger" onClick={() => void applyImport(pendingImport)}>
              {t("importAction")}
            </button>
          </div>
        </Modal>
      )}

      {pendingReboot && (
        <Modal className="confirm-modal" onClose={() => setPendingReboot(null)}>
          <h2>{t("rebootTitle")}</h2>
          <p>{t("rebootDesc", { name: pendingReboot.name })}</p>
          <div className="modal-footer">
            <button className="button secondary" onClick={() => setPendingReboot(null)}>{t("cancel")}</button>
            <button className="button danger" onClick={() => void handleReboot()} disabled={rebootingId !== null}>
              {rebootingId ? t("rebooting") : t("rebootNow")}
            </button>
          </div>
        </Modal>
      )}

      {pendingDelete && (
        <Modal className="confirm-modal" onClose={() => setPendingDelete(null)}>
          <h2>{t("deleteTitle")}</h2>
          <p>{t("deleteDesc", { name: pendingDelete.name })}</p>
          <div className="modal-footer">
            <button className="button secondary" onClick={() => setPendingDelete(null)}>{t("cancel")}</button>
            <button className="button danger" onClick={() => void handleDelete()}>{t("delete")}</button>
          </div>
        </Modal>
      )}
    </div>
  );
}

export default App;
