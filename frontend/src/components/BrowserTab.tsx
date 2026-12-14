import React, { useState } from 'react';
import type { AppSettings, TabInfo } from '../types/browser';
import { formatDisplayUrl, formatTabTitle, getFaviconUrl, isInternalUrl, sendCommand } from '../bridge/ipc';
import { CloseIcon, GlobeIcon } from './Icons';

interface BrowserTabProps {
  tab: TabInfo;
  isActive: boolean;
  isClosing: boolean;
  maximized: boolean;
  vertical?: boolean;
  settings: AppSettings;
  onRequestClose: (id: number) => void;
}

export const BrowserTab: React.FC<BrowserTabProps> = ({
  tab,
  isActive,
  isClosing,
  maximized,
  vertical = false,
  settings,
  onRequestClose,
}) => {
  const [imgErr, setImgErr] = useState(false);
  const label = formatTabTitle(tab);
  const favUrl = getFaviconUrl(tab.url);
  const internal = isInternalUrl(tab.url);

  const tooltip =
    settings.tab_hover_mode !== 'none'
      ? `${label}\n${formatDisplayUrl(tab.url) || 'New Tab'}${tab.private ? ' (Private)' : ''}`
      : undefined;

  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.button === 1) {
      e.preventDefault();
      if (settings.middle_click_close) onRequestClose(tab.id);
    } else if (e.button === 0 && !isActive) {
      sendCommand({ type: 'SwitchTab', id: tab.id });
    }
  };

  const renderFavicon = () => {
    if (tab.loading) {
      return (
        <div className="w-[13px] h-[13px] rounded-full border-[1.8px] border-[var(--nv-accent)]/25 border-t-[var(--nv-accent)] animate-spin" />
      );
    }
    if (internal) {
      return <img src="/logo.png" alt="" className="w-[14px] h-[14px] rounded-[3px] object-contain" />;
    }
    if (favUrl && !imgErr) {
      return (
        <img
          src={favUrl}
          alt=""
          onError={() => setImgErr(true)}
          className="w-[14px] h-[14px] rounded-[3px] object-contain"
        />
      );
    }
    return <GlobeIcon className="w-[13px] h-[13px]" />;
  };

  const dimRing =
    !isActive && settings.inactive_tabs_dim
      ? 'opacity-60 outline-1 outline-dashed outline-[var(--nv-accent)]/35 outline-offset-2 rounded-full'
      : '';

  if (vertical) {
    return (
      <div
        data-tab-item="1"
        onMouseDown={handleMouseDown}
        title={tooltip}
        className={`group flex items-center gap-2 h-8 px-2.5 rounded-[7px] cursor-pointer shrink-0 transition-colors ${
          isActive
            ? 'bg-[var(--nv-bar)] text-[var(--nv-fg)]'
            : 'text-[var(--nv-fg-muted)] hover:bg-[var(--nv-tab-hover)] hover:text-[var(--nv-fg)]'
        } ${tab.private && isActive ? 'ring-1 ring-inset ring-violet-400/50' : ''}`}
      >
        <div className={`w-[15px] h-[15px] grid place-items-center shrink-0 ${dimRing}`}>
          {renderFavicon()}
        </div>
        <span className="flex-1 truncate text-[12px] leading-none">{label}</span>
        {!settings.hide_tab_close && (
          <button
            type="button"
            onMouseDown={(e) => {
              e.stopPropagation();
              onRequestClose(tab.id);
            }}
            className="w-[18px] h-[18px] rounded-[5px] grid place-items-center text-[var(--nv-fg-muted)] opacity-75 hover:opacity-100 hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0"
          >
            <CloseIcon className="w-3 h-3" strokeWidth={2} />
          </button>
        )}
      </div>
    );
  }

  return (
    <div
      data-tab-item="1"
      onMouseDown={handleMouseDown}
      title={tooltip}
      className={`nv-tab-enter group flex items-center gap-[7px] rounded-t-[8px] select-none overflow-hidden transition-[max-width,min-width,padding,opacity,background-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
        maximized ? 'h-[36px]' : 'h-[32px]'
      } ${
        isClosing
          ? 'max-w-0 min-w-0 px-0 opacity-0 pointer-events-none'
          : settings.scrollable_tabs
          ? 'min-w-[135px] basis-[175px] shrink-0 px-[9px] opacity-100'
          : 'flex-1 min-w-[48px] max-w-[215px] px-[9px] opacity-100'
      } ${
        isActive
          ? 'bg-[var(--nv-bar)] text-[var(--nv-fg)]'
          : 'bg-transparent text-[var(--nv-fg-muted)] hover:bg-[var(--nv-tab-hover)] hover:text-[var(--nv-fg)]'
      } ${tab.private && isActive ? 'shadow-[inset_0_2px_0_#a78bfa]' : ''}`}
    >
      <div className={`w-[15px] h-[15px] grid place-items-center shrink-0 ${dimRing}`}>
        {renderFavicon()}
      </div>
      <span className="flex-1 truncate text-[12px] leading-none">{label}</span>
      {!settings.hide_tab_close && (
        <button
          type="button"
          onMouseDown={(e) => {
            e.stopPropagation();
            onRequestClose(tab.id);
          }}
          title="Close tab (Ctrl+W)"
          className="w-[18px] h-[18px] rounded-[5px] grid place-items-center text-[var(--nv-fg-muted)] opacity-75 hover:opacity-100 hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0"
        >
          <CloseIcon className="w-3 h-3" strokeWidth={2} />
        </button>
      )}
    </div>
  );
};
