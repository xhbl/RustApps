import { useRef, useState } from "react";
import type { Device } from "../types";
import { useSettings } from "../settings";

interface Props {
  initial: Device;
  isEditing: boolean;
  onSave: (device: Device) => void;
  onCancel: () => void;
}

export function DeviceForm({ initial, isEditing, onSave, onCancel }: Props) {
  const { t } = useSettings();
  const [draft, setDraft] = useState<Device>({ ...initial });
  const [showPassword, setShowPassword] = useState(false);
  // Only a press that starts and ends on the backdrop closes the form; see components/Modal.tsx.
  const pressedBackdrop = useRef(false);

  const update = <K extends keyof Device>(key: K, value: Device[K]) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
  };

  const handleSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    const name = draft.name.trim();
    const host = draft.host.trim();
    if (!name || !host) return;
    onSave({
      ...draft,
      name,
      host,
      port: Number.isFinite(draft.port) ? draft.port : 80,
    });
  };

  return (
    <div
      className="modal-backdrop"
      onPointerDown={(event) => {
        pressedBackdrop.current = event.button === 0 && event.target === event.currentTarget;
      }}
      onPointerUp={(event) => {
        if (pressedBackdrop.current && event.button === 0 && event.target === event.currentTarget) {
          onCancel();
        }
        pressedBackdrop.current = false;
      }}
    >
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label={t(isEditing ? "editDevice" : "addDevice")}
      >
        <form onSubmit={handleSubmit}>
          <div className="modal-header">
            <h2>{t(isEditing ? "editDevice" : "addDevice")}</h2>
            <button type="button" className="icon-button" onClick={onCancel} aria-label={t("close")}>
              ×
            </button>
          </div>

          <div className="modal-body">
            <label className="field">
              <span>{t("deviceName")}</span>
              <input
                autoFocus
                value={draft.name}
                onChange={(e) => update("name", e.target.value)}
                placeholder={t("namePlaceholder")}
                required
              />
            </label>

            <div className="field-row">
              <label className="field">
                <span>{t("protocol")}</span>
                <select
                  value={draft.scheme}
                  onChange={(e) => {
                    const scheme = e.target.value as "http" | "https";
                    setDraft((prev) => ({
                      ...prev,
                      scheme,
                      port: scheme === "https" ? 443 : 80,
                    }));
                  }}
                >
                  <option value="http">HTTP</option>
                  <option value="https">HTTPS</option>
                </select>
              </label>
              <label className="field field-host">
                <span>{t("address")}</span>
                <input
                  value={draft.host}
                  onChange={(e) => update("host", e.target.value)}
                  placeholder={t("addressPlaceholder")}
                  required
                />
              </label>
              <label className="field field-port">
                <span>{t("port")}</span>
                <input
                  type="number"
                  min={1}
                  max={65535}
                  value={draft.port}
                  onChange={(e) => update("port", Number(e.target.value))}
                />
              </label>
            </div>

            <div className="field-row">
              <label className="field">
                <span>{t("username")}</span>
                <input
                  value={draft.username}
                  onChange={(e) => update("username", e.target.value)}
                  placeholder="root"
                  autoComplete="off"
                />
              </label>
              <label className="field">
                <span>{t("password")}</span>
                <div className="password-input">
                  <input
                    type={showPassword ? "text" : "password"}
                    value={draft.password}
                    onChange={(e) => update("password", e.target.value)}
                    placeholder={t("passwordPlaceholder")}
                    autoComplete="new-password"
                  />
                  <button
                    type="button"
                    className="toggle-password"
                    onClick={() => setShowPassword((v) => !v)}
                    aria-label={t(showPassword ? "hidePassword" : "showPassword")}
                  >
                    {t(showPassword ? "hide" : "show")}
                  </button>
                </div>
              </label>
            </div>

            <label className="field">
              <span>{t("authMode")}</span>
              <select
                value={draft.authMode}
                onChange={(e) => update("authMode", e.target.value as "luci" | "none")}
              >
                <option value="luci">{t("authLuci")}</option>
                <option value="none">{t("authManual")}</option>
              </select>
              <small className="hint">{t("authHint")}</small>
            </label>
          </div>

          <div className="modal-footer device-form-footer">
            <label className="enable-toggle">
              <input
                type="checkbox"
                checked={draft.enabled !== false}
                onChange={(e) => update("enabled", e.target.checked)}
              />
              <span className="switch" aria-hidden="true" />
              <span>{t("enabled")}</span>
            </label>
            <div className="modal-actions">
              <button type="button" className="button secondary" onClick={onCancel}>
                {t("cancel")}
              </button>
              <button type="submit" className="button primary" disabled={!draft.name.trim() || !draft.host.trim()}>
                {t(isEditing ? "saveChanges" : "addDevice")}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
