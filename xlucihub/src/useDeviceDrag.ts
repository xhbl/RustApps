import { useCallback, useEffect, useRef, useState } from "react";
import type { MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from "react";
import type { Device } from "./types";

/** How long a press must last before dragging starts (same for mouse and touch, so a press-drag cannot steal a click) */
const LONG_PRESS_MS = 420;
/** Moving further than this before the long press fires counts as a scroll, not a drag */
const MOVE_TOLERANCE = 8;

interface DragSession {
  id: string;
  pointerId: number;
  startX: number;
  startY: number;
  el: HTMLElement;
  timer: number;
  active: boolean;
}

export interface DragState {
  id: string;
  overId: string | null;
  after: boolean;
}

interface Options {
  devices: Device[];
  onOpen: (device: Device) => void;
  onReorder: (next: Device[]) => void;
  onDragStart?: () => void;
}

/**
 * Long-press drag to reorder cards.
 * - A 420 ms press starts the drag; the card follows the pointer, drops into place on release, and the caller saves the order.
 * - A non-passive touchmove blocks page scrolling during the drag so the browser cannot take the gesture over.
 * - The click that follows a drag is swallowed so it cannot open LuCI by accident.
 */
export function useDeviceDrag({ devices, onOpen, onReorder, onDragStart }: Options) {
  const session = useRef<DragSession | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const [drag, setDrag] = useState<DragState | null>(null);
  const suppressClick = useRef(false);

  // Keep callbacks in a ref so handlers never operate on stale data
  const devicesRef = useRef(devices);
  devicesRef.current = devices;
  const openRef = useRef(onOpen);
  openRef.current = onOpen;
  const reorderRef = useRef(onReorder);
  reorderRef.current = onReorder;
  const startRef = useRef(onDragStart);
  startRef.current = onDragStart;

  const commit = useCallback((next: DragState | null) => {
    dragRef.current = next;
    setDrag(next);
  }, []);

  useEffect(() => {
    const blockScroll = (e: TouchEvent) => {
      if (dragRef.current && e.cancelable) e.preventDefault();
    };
    document.addEventListener("touchmove", blockScroll, { passive: false });
    return () => document.removeEventListener("touchmove", blockScroll);
  }, []);

  useEffect(() => {
    if (!drag) return;
    document.body.classList.add("is-dragging");
    return () => document.body.classList.remove("is-dragging");
  }, [drag !== null]); // eslint-disable-line react-hooks/exhaustive-deps

  /** Finds the nearest card to the pointer and decides whether to insert before or after it */
  const findTarget = (x: number, y: number, selfId: string) => {
    const cards = Array.from(document.querySelectorAll<HTMLElement>("[data-device-id]"));
    let bestId: string | null = null;
    let bestAfter = false;
    let bestDist = Number.POSITIVE_INFINITY;
    for (const el of cards) {
      const id = el.dataset.deviceId;
      if (!id || id === selfId) continue;
      const rect = el.getBoundingClientRect();
      const nx = Math.max(rect.left, Math.min(x, rect.right));
      const ny = Math.max(rect.top, Math.min(y, rect.bottom));
      const dist = Math.hypot(x - nx, y - ny);
      if (dist < bestDist) {
        bestDist = dist;
        bestId = id;
        bestAfter = y > rect.top + rect.height / 2;
      }
    }
    return bestId ? { id: bestId, after: bestAfter } : null;
  };

  const endDrag = (el: HTMLElement, active: boolean, saved: DragState | null, cancelled: boolean) => {
    el.style.transform = "";
    if (!active) return;

    commit(null);
    // Swallow the click that follows a drag, so a device never opens by accident
    suppressClick.current = true;
    window.setTimeout(() => {
      suppressClick.current = false;
    }, 260);

    if (cancelled || !saved?.overId) return;

    const list = devicesRef.current;
    const from = list.findIndex((item) => item.id === saved.id);
    const overIndex = list.findIndex((item) => item.id === saved.overId);
    if (from < 0 || overIndex < 0 || from === overIndex) return;

    const next = [...list];
    const [moved] = next.splice(from, 1);
    let to = from < overIndex ? overIndex - 1 : overIndex;
    if (saved.after) to += 1;
    next.splice(to, 0, moved);
    if (next.every((item, index) => item.id === list[index].id)) return;
    reorderRef.current(next);
  };

  const onPointerDown = (e: ReactPointerEvent<HTMLElement>, device: Device) => {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    const target = e.target as HTMLElement;
    // Buttons inside a card (name, address, chevron, actions) do not start a drag
    if (target.closest("button, a, input, textarea, select, .card-actions")) return;

    const el = e.currentTarget;
    const s: DragSession = {
      id: device.id,
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      el,
      timer: 0,
      active: false,
    };
    s.timer = window.setTimeout(() => {
      if (session.current !== s) return;
      s.active = true;
      try {
        el.setPointerCapture(s.pointerId);
      } catch {
        /* Skip a stale pointer; the drag works without pointer capture too */
      }
      startRef.current?.();
      s.el.style.transform = "translate3d(0, 0, 0) scale(1.015)";
      commit({ id: s.id, overId: null, after: false });
    }, LONG_PRESS_MS);
    session.current = s;
  };

  const onPointerMove = (e: ReactPointerEvent<HTMLElement>) => {
    const s = session.current;
    if (!s) return;

    if (!s.active) {
      // Moved before the long press fired: treat it as a scroll and give up
      if (Math.hypot(e.clientX - s.startX, e.clientY - s.startY) > MOVE_TOLERANCE) {
        window.clearTimeout(s.timer);
        session.current = null;
      }
      return;
    }

    if (e.cancelable) e.preventDefault();
    const dx = e.clientX - s.startX;
    const dy = e.clientY - s.startY;
    // Set transform directly so pointermove never re-renders the whole list
    s.el.style.transform = `translate3d(${dx}px, ${dy}px, 0) scale(1.015)`;
    const target = findTarget(e.clientX, e.clientY, s.id);
    const overId = target?.id ?? null;
    const after = target?.after ?? false;
    const current = dragRef.current;
    if (current && current.overId === overId && current.after === after) return;
    commit({ id: s.id, overId, after });
  };

  const onPointerUp = () => {
    const s = session.current;
    if (!s) return;
    window.clearTimeout(s.timer);
    session.current = null;
    const saved = dragRef.current;
    if (s.active) {
      try {
        s.el.releasePointerCapture(s.pointerId);
      } catch {
        /* ignore */
      }
    }
    endDrag(s.el, s.active, saved, false);
  };

  const onPointerCancel = () => {
    const s = session.current;
    if (!s) return;
    window.clearTimeout(s.timer);
    session.current = null;
    endDrag(s.el, s.active, dragRef.current, true);
  };

  /** A click on the card opens LuCI; buttons inside handle their own clicks */
  const onClick = (e: ReactMouseEvent<HTMLElement>, device: Device) => {
    if (suppressClick.current) return;
    const target = e.target as HTMLElement;
    if (target.closest("button, a, input, textarea, select, .card-actions")) return;
    openRef.current(device);
  };

  const cardProps = (device: Device) => ({
    "data-device-id": device.id,
    onPointerDown: (e: ReactPointerEvent<HTMLElement>) => onPointerDown(e, device),
    onPointerMove,
    onPointerUp,
    onPointerCancel,
    onClick: (e: ReactMouseEvent<HTMLElement>) => onClick(e, device),
  });

  const cardDragClass = (id: string) => {
    if (!drag) return "";
    if (drag.id === id) return "dragging";
    if (drag.overId === id) return drag.after ? "drop-after" : "drop-before";
    return "";
  };

  return { drag, cardProps, cardDragClass };
}
