import { useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { Brush, Eraser, Redo2, Square, Undo2, X } from "lucide-react";

type MaskToolMode = "brush" | "box" | "eraser";

interface MaskOverlayProps {
  imageUrl: string;
  naturalWidth: number;
  naturalHeight: number;
  initialMaskDataUrl?: string | null;
  onMaskChange: (maskBase64: string | null) => void;
  onExit: () => void;
  busy: boolean;
}

const MAX_HISTORY = 20;
const SOLID_MASK_COLOR = "#38bdf8";
const SOLID_BOX_STROKE = "#0284c7";

export function MaskOverlay({
  imageUrl,
  naturalWidth,
  naturalHeight,
  initialMaskDataUrl = null,
  onMaskChange,
  onExit,
  busy,
}: MaskOverlayProps) {
  const { t } = useTranslation();
  const stageRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const restoreAppliedRef = useRef<string | null>(null);

  const drawState = useRef<{
    drawing: boolean;
    startX: number;
    startY: number;
    snapshot: ImageData | null;
  }>({ drawing: false, startX: 0, startY: 0, snapshot: null });

  const [stageSize, setStageSize] = useState({ w: 720, h: 420 });
  const [mode, setMode] = useState<MaskToolMode>("brush");
  const [brushScreenSize, setBrushScreenSize] = useState(32);
  const [cursorPos, setCursorPos] = useState<{ x: number; y: number } | null>(null);
  const [hasMask, setHasMask] = useState(false);
  const [undoStack, setUndoStack] = useState<ImageData[]>([]);
  const [redoStack, setRedoStack] = useState<ImageData[]>([]);

  // Track available stage area so image and mask canvas stay 1:1 pixel-aligned across resizes.
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return undefined;
    const updateSize = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        setStageSize((prev) =>
          Math.abs(prev.w - rect.width) < 1 && Math.abs(prev.h - rect.height) < 1
            ? prev
            : { w: rect.width, h: rect.height },
        );
      }
    };
    updateSize();
    const raf = window.requestAnimationFrame(updateSize);
    window.addEventListener("resize", updateSize);
    const ro =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver((entries) => {
            const cr = entries[0]?.contentRect;
            if (cr && cr.width > 0 && cr.height > 0) {
              setStageSize((prev) =>
                Math.abs(prev.w - cr.width) < 1 && Math.abs(prev.h - cr.height) < 1
                  ? prev
                  : { w: cr.width, h: cr.height },
              );
            }
          })
        : null;
    ro?.observe(el);
    return () => {
      window.cancelAnimationFrame(raf);
      window.removeEventListener("resize", updateSize);
      ro?.disconnect();
    };
  }, []);

  const fitBox = useMemo(() => {
    const nw = Math.max(1, naturalWidth);
    const nh = Math.max(1, naturalHeight);
    const availW = Math.max(64, stageSize.w - 16);
    const availH = Math.max(64, stageSize.h - 16);
    const scale = Math.min(availW / nw, availH / nh);
    return {
      scale,
      width: Math.max(1, Math.floor(nw * scale)),
      height: Math.max(1, Math.floor(nh * scale)),
    };
  }, [stageSize, naturalWidth, naturalHeight]);

  const computeHasMaskAndEmit = (emit = true) => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return false;
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let nonEmpty = false;
    for (let i = 3; i < data.length; i += 16) {
      if (data[i] > 16) {
        nonEmpty = true;
        break;
      }
    }
    setHasMask(nonEmpty);
    if (emit) {
      onMaskChange(nonEmpty ? canvas.toDataURL("image/png") : null);
    }
    return nonEmpty;
  };

  // Initialize / reset backing canvas when image or resolution changes.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.width = Math.max(1, naturalWidth);
    canvas.height = Math.max(1, naturalHeight);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    setUndoStack([]);
    setRedoStack([]);
    setHasMask(false);
    restoreAppliedRef.current = null;

    if (initialMaskDataUrl) {
      restoreAppliedRef.current = initialMaskDataUrl;
      const img = new Image();
      img.onload = () => {
        const c = canvasRef.current;
        const cCtx = c?.getContext("2d");
        if (!c || !cCtx || restoreAppliedRef.current !== initialMaskDataUrl) return;
        cCtx.setTransform(1, 0, 0, 1, 0, 0);
        cCtx.globalCompositeOperation = "source-over";
        cCtx.clearRect(0, 0, c.width, c.height);
        cCtx.drawImage(img, 0, 0, c.width, c.height);
        computeHasMaskAndEmit(true);
      };
      img.src = initialMaskDataUrl;
    } else {
      onMaskChange(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [imageUrl, naturalWidth, naturalHeight]);

  const getCanvasPoint = (e: PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0, localX: 0, localY: 0 };
    const rect = canvas.getBoundingClientRect();
    const localX = e.clientX - rect.left;
    const localY = e.clientY - rect.top;
    const scaleX = canvas.width / Math.max(1, rect.width);
    const scaleY = canvas.height / Math.max(1, rect.height);
    return {
      x: localX * scaleX,
      y: localY * scaleY,
      localX,
      localY,
    };
  };

  const getNaturalBrushSize = () => {
    return Math.max(2, brushScreenSize / Math.max(0.05, fitBox.scale));
  };

  const pushUndoSnapshot = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const snap = ctx.getImageData(0, 0, canvas.width, canvas.height);
    setUndoStack((prev) => [...prev.slice(-(MAX_HISTORY - 1)), snap]);
    setRedoStack([]);
  };

  const onPointerDown = (e: PointerEvent<HTMLCanvasElement>) => {
    if (busy) return;
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    canvas.setPointerCapture(e.pointerId);
    const pt = getCanvasPoint(e);
    setCursorPos({ x: pt.localX, y: pt.localY });
    pushUndoSnapshot();
    const snap = ctx.getImageData(0, 0, canvas.width, canvas.height);
    drawState.current = { drawing: true, startX: pt.x, startY: pt.y, snapshot: snap };

    if (mode === "brush" || mode === "eraser") {
      const natSize = getNaturalBrushSize();
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalCompositeOperation = mode === "eraser" ? "destination-out" : "source-over";
      ctx.fillStyle = SOLID_MASK_COLOR;
      ctx.beginPath();
      ctx.arc(pt.x, pt.y, natSize / 2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  };

  const onPointerMove = (e: PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const pt = getCanvasPoint(e);
    setCursorPos({ x: pt.localX, y: pt.localY });
    if (!drawState.current.drawing) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    if (mode === "box") {
      if (drawState.current.snapshot) {
        ctx.putImageData(drawState.current.snapshot, 0, 0);
      }
      const x = Math.min(drawState.current.startX, pt.x);
      const y = Math.min(drawState.current.startY, pt.y);
      const w = Math.abs(pt.x - drawState.current.startX);
      const h = Math.abs(pt.y - drawState.current.startY);
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalCompositeOperation = "source-over";
      ctx.fillStyle = SOLID_MASK_COLOR;
      ctx.strokeStyle = SOLID_BOX_STROKE;
      ctx.lineWidth = Math.max(2, Math.round(canvas.width / 400));
      ctx.fillRect(x, y, w, h);
      ctx.strokeRect(x, y, w, h);
      ctx.restore();
      return;
    }

    const natSize = getNaturalBrushSize();
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = mode === "eraser" ? "destination-out" : "source-over";
    ctx.strokeStyle = SOLID_MASK_COLOR;
    ctx.lineWidth = natSize;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.beginPath();
    ctx.moveTo(drawState.current.startX, drawState.current.startY);
    ctx.lineTo(pt.x, pt.y);
    ctx.stroke();
    ctx.restore();
    drawState.current.startX = pt.x;
    drawState.current.startY = pt.y;
  };

  const onPointerUp = (e: PointerEvent<HTMLCanvasElement>) => {
    if (!drawState.current.drawing) return;
    drawState.current.drawing = false;
    drawState.current.snapshot = null;
    try {
      canvasRef.current?.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    computeHasMaskAndEmit(true);
  };

  const handleUndo = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || undoStack.length === 0) return;
    const cur = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const prev = undoStack[undoStack.length - 1];
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.putImageData(prev, 0, 0);
    setUndoStack((s) => s.slice(0, -1));
    setRedoStack((s) => [...s, cur]);
    computeHasMaskAndEmit(true);
  };

  const handleRedo = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || redoStack.length === 0) return;
    const cur = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const next = redoStack[redoStack.length - 1];
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.putImageData(next, 0, 0);
    setRedoStack((s) => s.slice(0, -1));
    setUndoStack((s) => [...s, cur]);
    computeHasMaskAndEmit(true);
  };

  const handleClear = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    pushUndoSnapshot();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    // Guarantee zeroed backing pixels across all WebView2 GPU canvas drivers.
    ctx.putImageData(ctx.createImageData(canvas.width, canvas.height), 0, 0);
    setHasMask(false);
    onMaskChange(null);
  };

  const toolBtn = (active: boolean) =>
    `inline-flex flex-1 items-center justify-center gap-1 rounded-lg border py-1.5 text-[11px] font-medium whitespace-nowrap transition cursor-pointer ${
      active
        ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
        : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
    }`;

  return (
    <div className="flex h-full min-h-0 w-full items-stretch gap-3">
      {/* Left: Exact 1:1 fitted stage (image and canvas share identical dimensions) */}
      <div
        ref={stageRef}
        className="flex h-full min-h-0 min-w-0 flex-1 items-center justify-center overflow-hidden"
      >
        <div
          style={{ width: `${fitBox.width}px`, height: `${fitBox.height}px` }}
          className="relative shrink-0 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
        >
          <img
            src={imageUrl}
            alt="canvas"
            draggable={false}
            className="pointer-events-none block h-full w-full select-none"
          />
          <canvas
            ref={canvasRef}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerLeave={() => {
              setCursorPos(null);
            }}
            style={{ opacity: 0.55 }}
            className={`absolute inset-0 h-full w-full touch-none ${
              mode === "box" ? "cursor-crosshair" : "cursor-none"
            }`}
          />
          {cursorPos && mode !== "box" && !busy && (
            <div
              aria-hidden="true"
              style={{
                width: `${brushScreenSize}px`,
                height: `${brushScreenSize}px`,
                left: `${cursorPos.x - brushScreenSize / 2}px`,
                top: `${cursorPos.y - brushScreenSize / 2}px`,
              }}
              className={`pointer-events-none absolute rounded-full border-2 ${
                mode === "eraser"
                  ? "border-amber-300 bg-amber-300/15"
                  : "border-sky-300 bg-sky-400/20"
              }`}
            />
          )}
        </div>
      </div>

      {/* Right: Unified Vertical Bento Mask Control Panel */}
      <aside className="bento-card flex w-[228px] shrink-0 self-center max-h-full overflow-y-auto flex-col gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs">
        <div className="flex items-center justify-between">
          <span className="text-xs font-semibold text-[var(--text-primary)]">
            {t("studio.tools.inpaint")}
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={onExit}
            aria-label={t("studio.mask.exit")}
            className="rounded-full p-1 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] disabled:opacity-35 cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="grid grid-cols-1 gap-1.5">
          <button type="button" onClick={() => setMode("brush")} className={toolBtn(mode === "brush")}>
            <Brush className="h-3.5 w-3.5" />
            <span>{t("studio.mask.brush")}</span>
          </button>
          <button type="button" onClick={() => setMode("box")} className={toolBtn(mode === "box")}>
            <Square className="h-3.5 w-3.5" />
            <span>{t("studio.mask.box")}</span>
          </button>
          <button type="button" onClick={() => setMode("eraser")} className={toolBtn(mode === "eraser")}>
            <Eraser className="h-3.5 w-3.5" />
            <span>{t("studio.mask.eraser")}</span>
          </button>
        </div>

        {mode !== "box" && (
          <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2.5">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-[var(--text-muted)]">{t("studio.mask.size")}</span>
              <span className="tabular-nums font-medium text-[var(--text-primary)]">
                {brushScreenSize}px
              </span>
            </div>
            <input
              type="range"
              min={12}
              max={96}
              value={brushScreenSize}
              onChange={(e) => setBrushScreenSize(Number(e.target.value))}
              className="w-full accent-[var(--accent)]"
            />
          </div>
        )}

        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2.5">
          <div className="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              onClick={handleUndo}
              disabled={undoStack.length === 0 || busy}
              className="inline-flex items-center justify-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] py-1.5 text-[11px] text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
            >
              <Undo2 className="h-3.5 w-3.5" />
              <span>{t("studio.mask.undo")}</span>
            </button>
            <button
              type="button"
              onClick={handleRedo}
              disabled={redoStack.length === 0 || busy}
              className="inline-flex items-center justify-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] py-1.5 text-[11px] text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
            >
              <Redo2 className="h-3.5 w-3.5" />
              <span>{t("studio.mask.redo")}</span>
            </button>
          </div>
          <button
            type="button"
            onClick={handleClear}
            disabled={!hasMask || busy}
            className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] py-1.5 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
          >
            {t("studio.mask.clear")}
          </button>
        </div>

        <p className="text-[11px] leading-relaxed text-[var(--text-muted)]">
          {t("studio.mask.sideHint")}
        </p>
      </aside>
    </div>
  );
}
