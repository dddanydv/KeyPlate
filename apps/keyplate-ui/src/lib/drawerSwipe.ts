export interface DrawerSwipeOptions {
  isOpen: () => boolean;
  setOpen: (open: boolean) => void;
  setProgress: (progress: number | null) => void;
  getDrawerWidth: () => number;
  isBlocked?: () => boolean;
  breakpointPx?: number;
}

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

function hasHorizontalScrollToLeft(target: EventTarget | null): boolean {
  let node = target instanceof HTMLElement ? target : null;
  while (node && node !== document.body) {
    if (node.scrollWidth > node.clientWidth + 4) {
      const ox = window.getComputedStyle(node).overflowX;
      if ((ox === "auto" || ox === "scroll") && node.scrollLeft > 1) {
        return true;
      }
    }
    node = node.parentElement;
  }
  return false;
}

function isProtectedOpenTarget(target: EventTarget | null, startX: number): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.closest('input[type="range"], input, textarea, select, [data-no-drawer-swipe]')) {
    return true;
  }
  if (startX > 64 && target.closest(".sp-viewport, .sp-stage, .canvas-stage, canvas")) {
    return true;
  }
  return hasHorizontalScrollToLeft(target);
}

export function attachDrawerSwipe(opts: DrawerSwipeOptions): () => void {
  const breakpoint = opts.breakpointPx ?? 820;

  let tracking = false;
  let locked: "none" | "horizontal" | "vertical" = "none";
  let startedOpen = false;
  let startX = 0;
  let startY = 0;
  let lastX = 0;
  let lastTime = 0;
  let velocityX = 0;
  let currentProgress = 0;
  let drawerWidth = 276;

  function reset() {
    tracking = false;
    locked = "none";
    velocityX = 0;
    opts.setProgress(null);
  }

  function onTouchStart(e: TouchEvent) {
    if (window.innerWidth > breakpoint) return;
    if (e.touches.length !== 1) {
      if (tracking) reset();
      return;
    }
    if (opts.isBlocked?.()) return;

    const touch = e.touches[0];
    const openNow = opts.isOpen();

    if (!openNow) {
      const maxOpenZone = Math.max(140, window.innerWidth * 0.65);
      if (touch.clientX > maxOpenZone) return;
      if (isProtectedOpenTarget(e.target, touch.clientX)) return;
    } else if (
      e.target instanceof HTMLElement &&
      e.target.closest('input[type="range"]')
    ) {
      return;
    }

    tracking = true;
    locked = "none";
    startedOpen = openNow;
    startX = touch.clientX;
    startY = touch.clientY;
    lastX = touch.clientX;
    lastTime = performance.now();
    velocityX = 0;
    drawerWidth = Math.max(180, opts.getDrawerWidth());
    currentProgress = openNow ? 1 : 0;
  }

  function onTouchMove(e: TouchEvent) {
    if (!tracking) return;
    if (e.touches.length !== 1) {
      reset();
      return;
    }

    const touch = e.touches[0];
    const dx = touch.clientX - startX;
    const dy = touch.clientY - startY;

    if (locked === "none") {
      if (Math.hypot(dx, dy) < 12) return;
      const isHorizontal = Math.abs(dx) > Math.abs(dy) * 1.45;
      const rightDirection = startedOpen ? dx < -4 : dx > 4;
      if (!isHorizontal || !rightDirection) {
        locked = "vertical";
        tracking = false;
        return;
      }
      locked = "horizontal";
    }

    if (locked !== "horizontal") return;
    if (e.cancelable) e.preventDefault();

    const now = performance.now();
    const dt = Math.max(1, now - lastTime);
    const instantVx = (touch.clientX - lastX) / dt;
    velocityX = velocityX * 0.4 + instantVx * 0.6;
    lastX = touch.clientX;
    lastTime = now;

    currentProgress = startedOpen
      ? clamp(1 + dx / drawerWidth, 0, 1)
      : clamp(dx / drawerWidth, 0, 1);

    opts.setProgress(currentProgress);
  }

  function onTouchEnd() {
    if (!tracking) return;
    const wasHorizontal = locked === "horizontal";
    const finalProgress = currentProgress;
    const finalVx = velocityX;
    const wasOpen = startedOpen;
    reset();

    if (!wasHorizontal) return;
    if (wasOpen) {
      opts.setOpen(finalProgress > 0.68 && finalVx > -0.35);
    } else {
      opts.setOpen(finalProgress > 0.3 || finalVx > 0.35);
    }
  }

  function onResize() {
    if (window.innerWidth > breakpoint) {
      reset();
    }
  }

  window.addEventListener("touchstart", onTouchStart, { passive: true });
  window.addEventListener("touchmove", onTouchMove, { passive: false });
  window.addEventListener("touchend", onTouchEnd, { passive: true });
  window.addEventListener("touchcancel", reset, { passive: true });
  window.addEventListener("resize", onResize, { passive: true });

  return () => {
    reset();
    window.removeEventListener("touchstart", onTouchStart);
    window.removeEventListener("touchmove", onTouchMove);
    window.removeEventListener("touchend", onTouchEnd);
    window.removeEventListener("touchcancel", reset);
    window.removeEventListener("resize", onResize);
  };
}