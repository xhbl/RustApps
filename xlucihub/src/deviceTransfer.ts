import type { Translator } from "./i18n";

/**
 * Export and import share one set of failure reasons, and the backend reports them as short
 * codes rather than sentences, so the modal can speak whatever language the app is set to.
 *
 * A code that carries a position looks like "no-host:2" and names the offending entry.
 */
export function describeTransferError(error: unknown, t: Translator): string {
  const code = String(error);
  if (code.startsWith("no-host:")) {
    return t("importNoHost", { n: code.slice("no-host:".length) });
  }

  switch (code) {
    case "empty":
      return t("importEmpty");
    case "need-password":
      return t("importNeedPassword");
    case "wrong-password":
      return t("importWrongPassword");
    case "no-devices":
      return t("importNoDevices");
    default:
      // "bad-format", and anything unexpected: one message covers a paste that is not ours.
      return t("importInvalid");
  }
}
