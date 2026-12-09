import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, useState } from "react";
import {
  clipboardFilePaths,
  clipboardPng,
  expandDroppedPaths,
  readDroppedFiles,
  type DroppedFile,
} from "../../../lib/file-tools-client";
import { cn } from "../../../lib/cn";
import { messageOf } from "../../../lib/message";

const FILE_TOOLS_URL = "https://ce-file-tools.vercel.app/";
const FILE_TOOLS_ORIGIN = "https://ce-file-tools.vercel.app";
const DROP_MESSAGE = "ce-desktop-tools:file-drop";
const READY_MESSAGE = "ce-desktop-tools:file-drop-ready";
const RESULT_MESSAGE = "ce-desktop-tools:file-drop-result";

type Status = { tone: "busy" | "error"; text: string };

export function FileTools() {
  const frameRef = useRef<HTMLIFrameElement>(null);
  const readyRef = useRef(false);
  const requestRef = useRef(0);
  const resultRef = useRef<((ok: boolean, message: string) => void) | null>(null);
  const [status, setStatus] = useState<Status | null>(null);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.origin !== FILE_TOOLS_ORIGIN || !event.data) {
        return;
      }
      if (event.data.type === READY_MESSAGE) {
        readyRef.current = true;
        return;
      }
      if (event.data.type === RESULT_MESSAGE) {
        resultRef.current?.(event.data.ok === true, typeof event.data.message === "string" ? event.data.message : "");
        return;
      }
      if (event.data.type === DROP_MESSAGE && event.data.phase === "paste") {
        void pasteFromClipboard();
      }
    };
    window.addEventListener("message", onMessage);

    let unlisten: (() => void) | undefined;
    let cancelled = false;
    let hoverFrame = 0;
    let hoverPoint: { x: number; y: number } | null = null;

    const post = (payload: object, transfer?: ArrayBuffer[]) => {
      const frame = frameRef.current?.contentWindow;
      if (!frame) {
        return false;
      }
      frame.postMessage(payload, FILE_TOOLS_ORIGIN, transfer ?? []);
      return true;
    };

    const nudge = (payload: object) => {
      try {
        post(payload);
      } catch {
        // The frame is still on about:blank, so the target origin does not match yet.
      }
    };

    const pointInFrame = (position: { x: number; y: number }) => {
      const frame = frameRef.current;
      if (!frame) {
        return null;
      }
      const scale = window.devicePixelRatio || 1;
      const x = position.x / scale;
      const y = position.y / scale;
      const rect = frame.getBoundingClientRect();
      if (x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom) {
        return null;
      }
      return { x: x - rect.left, y: y - rect.top };
    };

    const waitForResult = () =>
      new Promise<{ ok: boolean; message: string }>((resolve) => {
        const timer = window.setTimeout(() => {
          resultRef.current = null;
          resolve({ ok: false, message: "File Tools could not take that drop. Restart the app and try again." });
        }, 30000);
        resultRef.current = (ok, message) => {
          window.clearTimeout(timer);
          resultRef.current = null;
          resolve({ ok, message });
        };
      });

    const publish = async (payload: object, files: DroppedFile[], request: number, failure: string) => {
      const posted = post(
        payload,
        files.map((file) => file.buffer),
      );
      if (!posted) {
        throw new Error("File Tools is still loading. Try again in a moment.");
      }
      const result = await waitForResult();
      if (request !== requestRef.current) {
        return;
      }
      setStatus(result.ok ? null : { tone: "error", text: result.message || failure });
    };

    const deliver = async (point: { x: number; y: number }, paths: string[], request: number) => {
      try {
        if (!readyRef.current) {
          throw new Error("File Tools is still loading. Drop the files again in a moment.");
        }
        const entries = await expandDroppedPaths(paths);
        if (request !== requestRef.current) {
          return;
        }
        const files = await readDroppedFiles(entries);
        if (request !== requestRef.current) {
          return;
        }
        await publish(
          { type: DROP_MESSAGE, phase: "drop", x: point.x, y: point.y, files },
          files,
          request,
          "That drop could not be opened.",
        );
      } catch (caught) {
        if (request === requestRef.current) {
          setStatus({ tone: "error", text: messageOf(caught) });
        }
      }
    };

    const pasteFromClipboard = async () => {
      let paths: string[];
      try {
        paths = await clipboardFilePaths();
      } catch (caught) {
        setStatus({ tone: "error", text: messageOf(caught) });
        return;
      }
      let png: ArrayBuffer | null = null;
      if (paths.length === 0) {
        try {
          const bytes = await clipboardPng();
          if (bytes.byteLength > 0) {
            png = bytes;
          }
        } catch (caught) {
          setStatus({ tone: "error", text: messageOf(caught) });
          return;
        }
      }
      if (paths.length === 0 && !png) {
        return;
      }
      const request = ++requestRef.current;
      setStatus({ tone: "busy", text: "Reading pasted files…" });
      try {
        if (!readyRef.current) {
          throw new Error("File Tools is still loading. Paste the files again in a moment.");
        }
        let files: DroppedFile[];
        if (png) {
          files = [
            {
              name: "pasted-file.png",
              relativePath: "pasted-file.png",
              type: "image/png",
              buffer: png,
            },
          ];
        } else {
          const entries = await expandDroppedPaths(paths);
          if (request !== requestRef.current) {
            return;
          }
          files = await readDroppedFiles(entries);
        }
        if (request !== requestRef.current) {
          return;
        }
        await publish({ type: DROP_MESSAGE, phase: "paste", files }, files, request, "That paste could not be opened.");
      } catch (caught) {
        if (request === requestRef.current) {
          setStatus({ tone: "error", text: messageOf(caught) });
        }
      }
    };

    const ping = window.setInterval(() => {
      if (readyRef.current) {
        window.clearInterval(ping);
        return;
      }
      nudge({ type: DROP_MESSAGE, phase: "ping" });
    }, 250);

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "leave") {
          hoverPoint = null;
          window.cancelAnimationFrame(hoverFrame);
          nudge({ type: DROP_MESSAGE, phase: "leave" });
          return;
        }
        const point = pointInFrame(payload.position);
        if (payload.type !== "drop") {
          hoverPoint = point;
          if (!point) {
            nudge({ type: DROP_MESSAGE, phase: "leave" });
            return;
          }
          if (hoverFrame) {
            return;
          }
          hoverFrame = window.requestAnimationFrame(() => {
            hoverFrame = 0;
            if (hoverPoint) {
              nudge({ type: DROP_MESSAGE, phase: "over", x: hoverPoint.x, y: hoverPoint.y });
            }
          });
          return;
        }
        hoverPoint = null;
        window.cancelAnimationFrame(hoverFrame);
        nudge({ type: DROP_MESSAGE, phase: "leave" });
        if (!point || payload.paths.length === 0) {
          return;
        }
        const request = ++requestRef.current;
        setStatus({ tone: "busy", text: "Reading dropped files…" });
        void deliver(point, payload.paths, request);
      })
      .then((stop) => {
        if (cancelled) {
          stop();
          return;
        }
        unlisten = stop;
      })
      .catch(() => undefined);

    return () => {
      cancelled = true;
      requestRef.current += 1;
      resultRef.current = null;
      window.clearInterval(ping);
      window.cancelAnimationFrame(hoverFrame);
      window.removeEventListener("message", onMessage);
      unlisten?.();
    };
  }, []);

  return (
    <section id="file-tools" className="relative flex min-h-0 min-w-0 flex-1 flex-col">
      <iframe
        id="file-tools-frame"
        title="File Tools"
        src={FILE_TOOLS_URL}
        ref={frameRef}
        className="min-h-0 w-full flex-1 border-0 bg-zinc-950"
      />
      {status ? (
        <p
          id="file-tools-status"
          className={cn(
            "pointer-events-none absolute top-3 left-1/2 z-10 max-w-md -translate-x-1/2 rounded-md border bg-zinc-900 px-3 py-2 text-center text-sm",
            status.tone === "error" ? "border-red-500 text-red-100" : "border-sky-500 text-sky-100",
          )}
        >
          {status.text}
        </p>
      ) : null}
    </section>
  );
}
