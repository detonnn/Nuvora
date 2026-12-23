import React, { useCallback, useEffect, useRef } from 'react';
import type { BrowserState } from '../types/browser';
import { sendCommand } from '../bridge/ipc';
import { AddressBar } from './AddressBar';
import { WindowControls } from './WindowControls';
import { detectTopResizeEdge, isInteractiveCaptionElement } from './TitleBar';
import {
  ArrowLeftIcon,
  ArrowRightIcon,
  CloseIcon,
  DownloadIcon,
  HomeIcon,
  MenuIcon,
  PrivateIcon,
  ReloadIcon,
} from './Icons';

interface NavigationBarProps {
  state: BrowserState;
}

export const NavigationBar: React.FC<NavigationBarProps> = ({ state }) => {
  const { settings } = state;
  const dragOrigin = useRef<{ x: number; y: number } | null>(null);
  const dlBtnRef = useRef<HTMLButtonElement | null>(null);

  const getDlAnchor = useCallback(() => {
    const r = dlBtnRef.current?.getBoundingClientRect();
    if (!r) return null;
    return { x: Math.round(r.right), y: Math.round(r.bottom), width: Math.round(r.width) };
  }, []);

  const reportDlAnchor = useCallback(() => {
    const anchor = getDlAnchor();
    if (anchor && anchor.x > 0 && anchor.y > 0) {
      sendCommand({ type: 'DownloadPopup', action: 'anchor', ...anchor });
    }
  }, [getDlAnchor]);

  useEffect(() => {
    reportDlAnchor();
    const onResize = () => reportDlAnchor();
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [reportDlAnchor, settings.show_home_button, settings.vertical_tabs, state.show_bookmarks_bar]);

  const handleBarMouseDown = (ev: React.MouseEvent) => {
    if (!settings.vertical_tabs || ev.button !== 0) return;
    const edge = detectTopResizeEdge(ev.clientX, ev.clientY, state.maximized, ev.target);
    if (edge) {
      ev.preventDefault();
      sendCommand({ type: 'Window', action: edge });
      return;
    }
    if (isInteractiveCaptionElement(ev.target)) return;
    dragOrigin.current = { x: ev.screenX, y: ev.screenY };
    const onMove = (me: MouseEvent) => {
      if (!dragOrigin.current) return;
      if ((me.buttons & 1) === 0) {
        dragOrigin.current = null;
        window.removeEventListener('mousemove', onMove);
      } else if (Math.hypot(me.screenX - dragOrigin.current.x, me.screenY - dragOrigin.current.y) >= 3) {
        dragOrigin.current = null;
        window.removeEventListener('mousemove', onMove);
        sendCommand({ type: 'Window', action: 'drag' });
      }
    };
    window.addEventListener('mousemove', onMove);
  };

  const handleBarDoubleClick = (ev: React.MouseEvent) => {
    if (!settings.vertical_tabs || ev.button !== 0) return;
    if (isInteractiveCaptionElement(ev.target)) return;
    sendCommand({ type: 'Window', action: 'max' });
  };

  const activeDownloads = (state.downloads || []).filter(
    (d) => d.status === 'running' || d.status === 'pending'
  );
  const activeDownload = activeDownloads[0];
  const hasActiveDownload = activeDownloads.length > 0;
  const downloadPct =
    activeDownload && activeDownload.bytes_total > 0
      ? Math.min(
          100,
          Math.round(((activeDownload.bytes_downloaded || 0) / activeDownload.bytes_total) * 100)
        )
      : null;

  return (
    <nav
      onMouseDown={handleBarMouseDown}
      onDoubleClick={handleBarDoubleClick}
      className="flex items-center gap-1 h-[40px] px-2 bg-[var(--nv-bar)] border-b border-[var(--nv-border-subtle)] select-none"
    >
      <button
        type="button"
        disabled={!state.can_go_back}
        onClick={() => sendCommand({ type: 'Back' })}
        title="Back (Alt+Left)"
        className="w-[30px] h-[30px] rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] enabled:hover:bg-[var(--nv-hover)] enabled:hover:text-[var(--nv-fg)] disabled:opacity-35 disabled:cursor-default shrink-0 transition-colors"
      >
        <ArrowLeftIcon className="w-[15px] h-[15px]" />
      </button>

      <button
        type="button"
        disabled={!state.can_go_forward}
        onClick={() => sendCommand({ type: 'Forward' })}
        title="Forward (Alt+Right)"
        className="w-[30px] h-[30px] rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] enabled:hover:bg-[var(--nv-hover)] enabled:hover:text-[var(--nv-fg)] disabled:opacity-35 disabled:cursor-default shrink-0 transition-colors"
      >
        <ArrowRightIcon className="w-[15px] h-[15px]" />
      </button>

      <button
        type="button"
        onClick={() => sendCommand({ type: state.loading ? 'Stop' : 'Reload' })}
        title={state.loading ? 'Stop loading (Esc)' : 'Reload (Ctrl+R)'}
        className="w-[30px] h-[30px] rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0 transition-colors"
      >
        {state.loading ? (
          <CloseIcon className="w-[15px] h-[15px]" />
        ) : (
          <ReloadIcon className="w-[15px] h-[15px]" />
        )}
      </button>

      {settings.show_home_button && (
        <button
          type="button"
          onClick={() => sendCommand({ type: 'Home' })}
          title="Home"
          className="w-[30px] h-[30px] rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0 transition-colors"
        >
          <HomeIcon className="w-[15px] h-[15px]" />
        </button>
      )}

      <AddressBar
        url={state.url}
        isPrivate={state.private}
        bookmarked={state.bookmarked}
        zoom={state.zoom}
        settings={settings}
      />

      <button
        ref={dlBtnRef}
        type="button"
        id="nv-download-btn"
        aria-haspopup="dialog"
        aria-label={
          hasActiveDownload
            ? `Downloads, ${activeDownloads.length} active${downloadPct !== null ? `, ${downloadPct}%` : ''}`
            : 'Downloads'
        }
        onKeyDown={(ev) => {
          if (ev.key === 'Escape') {
            sendCommand({ type: 'DownloadPopup', action: 'close' });
          }
        }}
        onClick={(ev) => {
          ev.stopPropagation();
          const anchor = getDlAnchor();
          sendCommand({
            type: 'DownloadPopup',
            action: 'toggle',
            ...(anchor || {}),
          });
        }}
        title={
          hasActiveDownload
            ? `Downloading${downloadPct !== null ? ` ${downloadPct}%` : ''} (Ctrl+J)`
            : 'Downloads (Ctrl+J)'
        }
        className={`relative w-[30px] h-[30px] rounded-[7px] grid place-items-center shrink-0 transition-colors ${
          hasActiveDownload
            ? 'text-[var(--nv-fg)]'
            : 'text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)]'
        }`}
      >
        <DownloadIcon
          className={`w-[15px] h-[15px] transition-transform ${hasActiveDownload ? 'nv-dl-bounce' : ''}`}
        />
        {hasActiveDownload && (
          <svg
            className="absolute inset-0 w-full h-full -rotate-90 pointer-events-none"
            viewBox="0 0 30 30"
          >
            <circle cx="15" cy="15" r="12.5" fill="none" stroke="currentColor" strokeOpacity="0.12" strokeWidth="1.5" />
            {downloadPct !== null ? (
              <circle
                cx="15" cy="15" r="12.5" fill="none" stroke="currentColor" strokeOpacity="0.75" strokeWidth="1.5" strokeLinecap="round"
                strokeDasharray={`${(downloadPct / 100) * (2 * Math.PI * 12.5)} ${2 * Math.PI * 12.5}`}
                className="transition-all duration-300"
              />
            ) : (
              <circle
                cx="15" cy="15" r="12.5" fill="none" stroke="currentColor" strokeOpacity="0.65" strokeWidth="1.5" strokeLinecap="round"
                strokeDasharray={`${(2 * Math.PI * 12.5) * 0.2} ${(2 * Math.PI * 12.5) * 0.8}`}
                className="nv-dl-spin"
                style={{ transformOrigin: '15px 15px' }}
              />
            )}
          </svg>
        )}
      </button>

      <button
        type="button"
        onClick={() => sendCommand({ type: 'NewTab', private: true })}
        title="New private tab (Ctrl+Shift+N)"
        className="w-[30px] h-[30px] rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0 transition-colors"
      >
        <PrivateIcon className="w-[15px] h-[15px]" />
      </button>

      <button
        type="button"
        id="menuBtn"
        onMouseDown={(ev) => {
          ev.stopPropagation();
          ev.preventDefault();
          sendCommand({ type: 'Menu', action: 'toggle' });
        }}
        title="Customize and control Nuvora"
        className={`w-[30px] h-[30px] rounded-[7px] grid place-items-center shrink-0 transition-colors ${
          state.menu_open
            ? 'text-[var(--nv-accent)] bg-[var(--nv-accent)]/15'
            : 'text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)]'
        }`}
      >
        <MenuIcon className="w-[15px] h-[15px]" />
      </button>

      {settings.vertical_tabs && (
        <WindowControls maximized={state.maximized} className="-mr-2 ml-1 h-[40px]" />
      )}
    </nav>
  );
};
