import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { setDownloadLabels, setZoom as setNativeZoom } from "./api";
import { resolveLang, translator, type Lang, type ResolvedLang, type Translator } from "./i18n";

const STORAGE_KEY = "xlucihub.settings.v1";

interface StoredSettings {
  showDisabled: boolean;
  showUnconnected: boolean;
  multiWindow: boolean;
  language: Lang;
  zoom: number;
}

const defaults: StoredSettings = {
  showDisabled: true,
  showUnconnected: true,
  multiWindow: true,
  language: "auto",
  zoom: 100,
};

function safeZoom(value: unknown): number {
  const zoom = typeof value === "number" && Number.isFinite(value) ? value : 100;
  return Math.min(150, Math.max(100, Math.round(zoom)));
}

function loadSettings(): StoredSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<StoredSettings>;
    const language =
      parsed.language === "zh-CN" || parsed.language === "en" || parsed.language === "auto"
        ? parsed.language
        : "auto";
    return {
      showDisabled: typeof parsed.showDisabled === "boolean" ? parsed.showDisabled : true,
      showUnconnected: typeof parsed.showUnconnected === "boolean" ? parsed.showUnconnected : true,
      multiWindow: typeof parsed.multiWindow === "boolean" ? parsed.multiWindow : true,
      language,
      zoom: safeZoom(parsed.zoom),
    };
  } catch {
    return defaults;
  }
}

interface SettingsContextValue extends StoredSettings {
  lang: ResolvedLang;
  t: Translator;
  setShowDisabled: (value: boolean) => void;
  setShowUnconnected: (value: boolean) => void;
  setMultiWindow: (value: boolean) => void;
  setLanguage: (value: Lang) => void;
  setZoom: (value: number) => void;
}

const SettingsContext = createContext<SettingsContextValue | null>(null);

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [settings, setSettings] = useState<StoredSettings>(loadSettings);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // When storage is unavailable (private mode), settings still apply to this session
    }
  }, [settings]);

  // Keep every webview in sync with the saved value, including the one that loaded these settings.
  useEffect(() => {
    setNativeZoom(settings.zoom).catch(() => {
      // The command is absent in older builds; settings still persist locally.
    });
  }, [settings.zoom]);

  const lang = useMemo(() => resolveLang(settings.language), [settings.language]);
  const t = useMemo(() => translator(lang), [lang]);

  // LuCI pages render their own toast, so the text has to live in the backend before a device opens.
  useEffect(() => {
    setDownloadLabels({
      working: t("downloadWorking"),
      saved: t("downloadSaved"),
      failed: t("downloadFailed"),
    }).catch(() => {
      // Keep the built-in fallback labels if the command is unavailable.
    });
  }, [t]);

  const value = useMemo<SettingsContextValue>(
    () => ({
      ...settings,
      lang,
      t,
      setShowDisabled: (showDisabled) => setSettings((prev) => ({ ...prev, showDisabled })),
      setShowUnconnected: (showUnconnected) => setSettings((prev) => ({ ...prev, showUnconnected })),
      setMultiWindow: (multiWindow) => setSettings((prev) => ({ ...prev, multiWindow })),
      setLanguage: (language) => setSettings((prev) => ({ ...prev, language })),
      setZoom: (zoom) => setSettings((prev) => ({ ...prev, zoom: safeZoom(zoom) })),
    }),
    [settings, lang, t],
  );

  return <SettingsContext.Provider value={value}>{children}</SettingsContext.Provider>;
}

export function useSettings(): SettingsContextValue {
  const ctx = useContext(SettingsContext);
  if (!ctx) throw new Error("useSettings must be used inside SettingsProvider");
  return ctx;
}
