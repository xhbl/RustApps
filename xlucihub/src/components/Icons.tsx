import logoUrl from "../assets/logo.png";

/**
 * App mark: the same master image the package icons come from (assets/logo-1024.png).
 * Exported at 144px by scripts/make-icons.py, so size and padding match the platform icons.
 */
export function LogoIcon() {
  return <img className="logo-image" src={logoUrl} alt="" draggable={false} aria-hidden="true" />;
}

export function PlusIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d="M12 5v14M5 12h14" />
    </svg>
  );
}

/** Expand/collapse chevron at the top right of a card; CSS rotates it 180 degrees when open. */
export function ChevronDownIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M6 9l6 6 6-6" />
    </svg>
  );
}
