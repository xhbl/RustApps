import { useRef, type ReactNode } from "react";

type Props = {
  /** Extra class for the panel itself, e.g. "confirm-modal" */
  className?: string;
  onClose: () => void;
  children: ReactNode;
};

/**
 * Backdrop plus panel for a dialog, closing only on a press that starts *and* ends on the
 * backdrop itself.
 *
 * Handing the backdrop a plain click handler is not enough: a click is reported on the nearest
 * common ancestor, so pressing inside a field, dragging the mouse over the text and releasing
 * outside the panel lands a click on the backdrop and dismisses the dialog mid-drag. Checking
 * where the press began rules that out.
 */
export function Modal({ className, onClose, children }: Props) {
  const pressedBackdrop = useRef(false);

  return (
    <div
      className="modal-backdrop"
      onPointerDown={(event) => {
        pressedBackdrop.current = event.button === 0 && event.target === event.currentTarget;
      }}
      onPointerUp={(event) => {
        if (pressedBackdrop.current && event.button === 0 && event.target === event.currentTarget) {
          onClose();
        }
        pressedBackdrop.current = false;
      }}
    >
      <div className={`modal ${className ?? ""}`.trim()}>{children}</div>
    </div>
  );
}
