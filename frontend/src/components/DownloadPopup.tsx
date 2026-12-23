import React, { useEffect, useRef, useState } from 'react';
import { nuvoraApi } from '../bridge/api';
import { sendCommand } from '../bridge/ipc';
import type { DownloadItem, ThemeMode } from '../types/browser';
import { FileTypeIcon } from './FileTypeIcon';
import { CloseIcon, DownloadIcon, FolderIcon } from './Icons';

export type DownloadPopupMode = 'hidden' | 'click' | 'toast';

export interface DownloadPopupPayload {
  mode: DownloadPopupMode;
  downloads: DownloadItem[];
  toastIds?: number[];
  theme?: ThemeMode;
}

declare global {
  interface Window {
    renderDownloadPopup?: (payload: DownloadPopupPayload) => void;
  }
}

export function formatBytesCompact(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let val = bytes / 1024;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i += 1;
  }
  return `${val >= 10 ? val.toFixed(0) : val.toFixed(1)} ${units[i]}`;
}

export function downloadStatusLabel(dl: DownloadItem, pct: number | null): string {
  if (dl.status === 'running' || dl.status === 'pending') {
    if (pct !== null) return `${pct}%`;
    return dl.status === 'pending' ? 'Starting…' : 'Downloading…';
  }
  if (dl.status === 'completed') {
    return dl.file_exists === false ? 'File moved or deleted' : 'Done';
  }
  if (dl.status === 'missing') return 'File moved or deleted';
  if (dl.status === 'cancelled') return 'Cancelled';
  if (dl.status === 'interrupted') return 'Interrupted';
  if (dl.status === 'failed') return dl.error || 'Failed';
  return dl.status;
}

export const DownloadPopup: React.FC = () => {
  const [payload, setPayload] = useState<DownloadPopupPayload>({
    mode: 'hidden',
    downloads: [],
    toastIds: [],
    theme: 'dark',
  });
  const [busyId, setBusyId] = useState<number | null>(null);
  const [inlineMsg, setInlineMsg] = useState<string>('');
  const msgTimer = useRef<number | null>(null);
  const dragOrigin = useRef<{ id: number; x: number; y: number; fired: boolean } | null>(null);

  const showMsg = (text: string) => {
    setInlineMsg(text);
    if (msgTimer.current) window.clearTimeout(msgTimer.current);
    msgTimer.current = window.setTimeout(() => setInlineMsg(''), 2800);
  };

  useEffect(() => {
    window.renderDownloadPopup = (next: DownloadPopupPayload) => {
      setPayload({
        mode: next.mode || 'hidden',
        downloads: Array.isArray(next.downloads) ? next.downloads : [],
        toastIds: Array.isArray(next.toastIds) ? next.toastIds : [],
        theme: next.theme || 'dark',
      });
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        sendCommand({ type: 'DownloadPopup', action: 'close' });
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      if (msgTimer.current) window.clearTimeout(msgTimer.current);
    };
  }, []);

  const themeClass =
    payload.theme === 'midnight'
      ? 'theme-midnight'
      : payload.theme === 'light'
      ? 'theme-light'
      : '';

  const isToast = payload.mode === 'toast';
  const maxItems = isToast ? 3 : 8;

  const visibleItems = (() => {
    if (isToast && payload.toastIds && payload.toastIds.length > 0) {
      const seen = new Set<number>();
      const matched: DownloadItem[] = [];
      for (const id of payload.toastIds) {
        if (seen.has(id)) continue;
        const found = payload.downloads.find((d) => d.id === id);
        if (found) {
          seen.add(id);
          matched.push(found);
        }
      }
      return matched.slice(0, maxItems);
    }
    return payload.downloads.slice(0, maxItems);
  })();

  const beginDragTracking = (dl: DownloadItem, ev: React.MouseEvent) => {
    if (ev.button !== 0 || isToast) return;
    if (dl.status !== 'completed' || !dl.file_exists) return;
    if (ev.target instanceof Element && ev.target.closest('button')) return;
    // Prevent WebView2 text selection / HTML drag while tracking native OLE drag.
    ev.preventDefault();
    dragOrigin.current = { id: dl.id, x: ev.clientX, y: ev.clientY, fired: false };
    const onMove = (me: MouseEvent) => {
      const origin = dragOrigin.current;
      if (!origin) return;
      if ((me.buttons & 1) === 0) {
        dragOrigin.current = null;
        window.removeEventListener('mousemove', onMove);
        return;
      }
      if (!origin.fired && Math.hypot(me.clientX - origin.x, me.clientY - origin.y) >= 5) {
        origin.fired = true;
        dragOrigin.current = null;
        window.removeEventListener('mousemove', onMove);
        void nuvoraApi.startDownloadDrag(origin.id).then((res) => {
          if (!res.ok) showMsg(res.error || 'Could not drag file.');
        });
      }
    };
    const onUp = () => {
      dragOrigin.current = null;
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  };

  const handleOpen = async (dl: DownloadItem) => {
    if (busyId === dl.id) return;
    if (dl.requires_confirmation) {
      sendCommand({ type: 'DownloadPopup', action: 'close' });
      sendCommand({ type: 'Downloads' });
      return;
    }
    setBusyId(dl.id);
    try {
      const res = await nuvoraApi.openDownloadFile(dl.id);
      if (!res.ok) {
        showMsg(res.error || 'Could not open file.');
      } else {
        sendCommand({ type: 'DownloadPopup', action: 'close' });
      }
    } finally {
      setBusyId(null);
    }
  };

  const handleShowInFolder = async (dl: DownloadItem) => {
    if (busyId === dl.id) return;
    setBusyId(dl.id);
    try {
      const res = await nuvoraApi.showDownloadInFolder(dl.id);
      if (!res.ok) showMsg(res.error || 'Could not open folder.');
    } finally {
      setBusyId(null);
    }
  };

  const handleRetry = async (dl: DownloadItem) => {
    if (busyId === dl.id) return;
    setBusyId(dl.id);
    try {
      const res = await nuvoraApi.retryDownload(dl.id);
      showMsg(res.ok ? 'Retrying download…' : res.error || 'Retry failed.');
    } finally {
      setBusyId(null);
    }
  };

  const handleRemove = async (dl: DownloadItem) => {
    if (busyId === dl.id) return;
    setBusyId(dl.id);
    try {
      const res = await nuvoraApi.removeDownloadFromHistory(dl.id);
      if (res.ok) {
        setPayload((prev) => ({
          ...prev,
          downloads: prev.downloads.filter((item) => item.id !== dl.id),
        }));
      } else {
        showMsg(res.error || 'Could not remove entry.');
      }
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div
      className={`h-screen w-screen bg-[var(--nv-card)] text-[var(--nv-fg)] border border-[var(--nv-border)] rounded-[12px] overflow-hidden select-none flex flex-col nv-dl-pop-enter ${themeClass}`}
      role={isToast ? 'status' : 'dialog'}
      aria-label={isToast ? 'Download notification' : 'Recent downloads'}
      onMouseEnter={() => {
        if (isToast) {
          sendCommand({ type: 'DownloadPopup', action: 'toast_pause' });
        }
      }}
      onMouseLeave={() => {
        if (isToast) {
          sendCommand({ type: 'DownloadPopup', action: 'toast_resume' });
        }
      }}
    >
      {!isToast && (
        <div className="shrink-0 flex items-center justify-between px-3.5 py-2.5 border-b border-[var(--nv-border-subtle)] bg-[var(--nv-bar)]/70">
          <div className="flex items-center gap-2 text-[12.5px] font-semibold tracking-[-0.01em]">
            <DownloadIcon className="w-3.5 h-3.5 text-[var(--nv-fg-muted)]" />
            <span>Recent downloads</span>
          </div>
          <button
            type="button"
            onClick={() => sendCommand({ type: 'DownloadPopup', action: 'close' })}
            aria-label="Close downloads popup"
            className="w-6 h-6 rounded-md grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] transition-colors"
          >
            <CloseIcon className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {inlineMsg && (
        <div className="px-3.5 py-1.5 text-[11px] text-rose-300 bg-rose-500/10 border-b border-[var(--nv-border-subtle)]">
          {inlineMsg}
        </div>
      )}

      <div className="flex-1 overflow-y-auto no-scrollbar py-1">
        {visibleItems.length === 0 ? (
          <div className="px-4 py-8 text-center text-[12px] text-[var(--nv-fg-muted)]">
            No recent downloads
          </div>
        ) : (
          visibleItems.map((dl) => {
            const running = dl.status === 'running' || dl.status === 'pending';
            const downloaded = typeof dl.bytes_downloaded === 'number' ? dl.bytes_downloaded : 0;
            const total = dl.bytes_total > 0 ? dl.bytes_total : 0;
            const pct = total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : null;
            const statusText = downloadStatusLabel(dl, running ? pct : null);
            const sizeText =
              running && total > 0
                ? `${formatBytesCompact(downloaded)} / ${formatBytesCompact(total)}`
                : formatBytesCompact(total || downloaded);
            const isMissing =
              dl.status === 'missing' || (dl.status === 'completed' && dl.file_exists === false);
            const isError = dl.status === 'failed' || isMissing;
            const statusClass =
              dl.status === 'completed' && !isMissing
                ? 'text-emerald-500 dark:text-emerald-400'
                : isError
                ? 'text-rose-500 dark:text-rose-300'
                : dl.status === 'cancelled' || dl.status === 'interrupted'
                ? 'text-amber-500 dark:text-amber-300'
                : 'text-[var(--nv-fg-muted)]';

            return (
              <div
                key={dl.id}
                draggable={false}
                onMouseDown={(ev) => beginDragTracking(dl, ev)}
                title={
                  !isToast && dl.status === 'completed' && dl.file_exists
                    ? 'Click filename to open, or drag to Desktop / Explorer'
                    : undefined
                }
                className="group flex items-center gap-2.5 mx-1.5 px-2 py-2 rounded-[8px] hover:bg-[var(--nv-hover)] transition-colors"
              >
                <FileTypeIcon
                  downloadId={dl.id}
                  fileExists={dl.file_exists}
                  fileName={dl.file_name}
                  mimeType={dl.mime_type}
                  size="md"
                />

                <div className="min-w-0 flex-1">
                  {dl.can_open ? (
                    <button
                      type="button"
                      disabled={busyId === dl.id}
                      onClick={() => void handleOpen(dl)}
                      title={`Open ${dl.file_name}`}
                      className="text-left text-[12.5px] font-medium leading-[1.3] truncate max-w-full block hover:text-[var(--nv-accent)] hover:underline disabled:opacity-50"
                    >
                      {dl.file_name}
                    </button>
                  ) : (
                    <div className="text-[12.5px] font-medium leading-[1.3] truncate">
                      {dl.file_name}
                    </div>
                  )}

                  <div className="text-[11px] leading-[1.3] truncate mt-0.5 text-[var(--nv-fg-muted)]">
                    <span className={statusClass}>{statusText}</span>
                    {sizeText ? ` · ${sizeText}` : ''}
                  </div>

                  {running && (
                    <div className="w-full h-[3px] rounded-full bg-[var(--nv-border)] overflow-hidden mt-1.5">
                      {pct !== null ? (
                        <div
                          className="h-full rounded-full bg-[var(--nv-accent)] transition-[width] duration-200 ease-out"
                          style={{ width: `${pct}%` }}
                        />
                      ) : (
                        <div className="nv-dl-indeterminate h-full w-1/3 rounded-full bg-[var(--nv-accent)]/80" />
                      )}
                    </div>
                  )}
                </div>

                <div className="flex items-center gap-0.5 shrink-0">
                  {!isToast && dl.can_show_in_folder && (
                    <button
                      type="button"
                      disabled={busyId === dl.id}
                      onClick={() => void handleShowInFolder(dl)}
                      title="Show in folder"
                      aria-label={`Show ${dl.file_name} in folder`}
                      className="w-7 h-7 rounded-md grid place-items-center text-[var(--nv-fg-muted)] hover:text-[var(--nv-fg)] hover:bg-[var(--nv-hover)] disabled:opacity-40 transition-colors"
                    >
                      <FolderIcon className="w-3.5 h-3.5" />
                    </button>
                  )}
                  {dl.can_retry && (
                    <button
                      type="button"
                      disabled={busyId === dl.id}
                      onClick={() => void handleRetry(dl)}
                      title="Retry download"
                      className="px-2 h-7 rounded-md text-[11px] font-medium text-[var(--nv-accent)] hover:bg-[var(--nv-hover)] disabled:opacity-40 transition-colors"
                    >
                      Retry
                    </button>
                  )}
                  {!isToast && (
                    <button
                      type="button"
                      disabled={busyId === dl.id}
                      onClick={() => void handleRemove(dl)}
                      title="Remove from history"
                      aria-label={`Remove ${dl.file_name} from history`}
                      className="w-7 h-7 rounded-md grid place-items-center text-[var(--nv-fg-muted)] opacity-70 group-hover:opacity-100 hover:text-rose-400 hover:bg-[var(--nv-hover)] disabled:opacity-40 transition-colors"
                    >
                      <CloseIcon className="w-3.5 h-3.5" />
                    </button>
                  )}
                  {isToast && dl.can_show_in_folder && (
                    <button
                      type="button"
                      disabled={busyId === dl.id}
                      onClick={() => void handleShowInFolder(dl)}
                      title="Show in folder"
                      aria-label={`Show ${dl.file_name} in folder`}
                      className="w-6 h-6 rounded-md grid place-items-center text-[var(--nv-fg-muted)] hover:text-[var(--nv-fg)] hover:bg-[var(--nv-hover)] transition-colors"
                    >
                      <FolderIcon className="w-3.5 h-3.5" />
                    </button>
                  )}
                  {isToast && (
                    <button
                      type="button"
                      onClick={() => sendCommand({ type: 'DownloadPopup', action: 'close' })}
                      aria-label="Dismiss notification"
                      className="w-6 h-6 rounded-md grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] transition-colors"
                    >
                      <CloseIcon className="w-3.5 h-3.5" />
                    </button>
                  )}
                </div>
              </div>
            );
          })
        )}
      </div>

      {!isToast && (
        <div className="shrink-0 relative z-10 px-2.5 py-2 border-t border-[var(--nv-border-subtle)] bg-[var(--nv-bar)]/45">
          <button
            type="button"
            onClick={() => sendCommand({ type: 'Downloads' })}
            className="w-full h-7 rounded-md text-[11.5px] font-medium text-[var(--nv-accent)] hover:bg-[var(--nv-hover)] transition-colors cursor-pointer"
          >
            Full download history
          </button>
        </div>
      )}
    </div>
  );
};
