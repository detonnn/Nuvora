import React, { useCallback, useEffect, useRef, useState } from 'react';
import type { AppSettings } from '../types/browser';
import { formatDisplayUrl, isInternalUrl, sendCommand } from '../bridge/ipc';
import { LockIcon, ShieldIcon, StarIcon } from './Icons';

interface AddressBarProps {
  url: string;
  isPrivate: boolean;
  bookmarked: boolean;
  zoom: number;
  settings: AppSettings;
}

const ENGINE_LABELS: Record<string, string> = {
  google: 'Google',
  duckduckgo: 'DuckDuckGo',
  brave: 'Brave',
  bing: 'Bing',
};

export const AddressBar: React.FC<AddressBarProps> = ({
  url,
  isPrivate,
  bookmarked,
  zoom,
  settings,
}) => {
  const boxRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [focused, setFocused] = useState(false);
  const [draft, setDraft] = useState(() => formatDisplayUrl(url));

  const pushOmniboxQuery = useCallback(
    (q: string) => {
      if (!settings.autocomplete) return;
      const el = boxRef.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      sendCommand({
        type: 'OmniboxUpdate',
        query: q,
        x: Math.round(r.left),
        y: Math.round(r.bottom),
        width: Math.round(r.width),
      });
    },
    [settings.autocomplete]
  );

  useEffect(() => {
    if (!focused) {
      setDraft(formatDisplayUrl(url));
    }
  }, [url, focused]);

  useEffect(() => {
    window.focusUrl = () => {
      const el = inputRef.current;
      if (el) {
        el.focus();
        el.select();
      }
    };
    window.blurUrl = () => {
      inputRef.current?.blur();
    };
    window.setOmniPreview = (val: string) => {
      setDraft(val);
    };
  }, []);

  const internal = isInternalUrl(url);
  const engName = ENGINE_LABELS[settings.search_engine] || 'Google';

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      sendCommand({ type: 'OmniboxMove', delta: 1 });
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      sendCommand({ type: 'OmniboxMove', delta: -1 });
    } else if (e.key === 'Enter') {
      e.preventDefault();
      sendCommand({ type: 'OmniboxAccept', fallback: draft });
      inputRef.current?.blur();
    } else if (e.key === 'Escape') {
      sendCommand({ type: 'OmniboxClose' });
      setDraft(formatDisplayUrl(url));
      inputRef.current?.blur();
    }
  };

  return (
    <div
      ref={boxRef}
      data-omnibox="1"
      className={`flex-1 h-[30px] min-w-0 rounded-full border bg-[var(--nv-omni)] flex items-center pl-2.5 pr-1.5 gap-2 transition-colors ${
        focused
          ? isPrivate
            ? 'border-violet-400 bg-[var(--nv-omni-focus)]'
            : 'border-[var(--nv-accent)] bg-[var(--nv-omni-focus)]'
          : 'border-[var(--nv-border)]'
      }`}
    >
      <span className="text-[var(--nv-fg-muted)] grid place-items-center shrink-0">
        {internal ? (
          <img src="/logo.png" alt="" className="w-[14px] h-[14px] object-contain" />
        ) : (
          <LockIcon className="w-[13px] h-[13px]" />
        )}
      </span>

      <input
        ref={inputRef}
        value={focused ? draft : formatDisplayUrl(url)}
        onChange={(e) => {
          const next = e.target.value;
          setDraft(next);
          pushOmniboxQuery(next);
        }}
        onClick={() => {
          if (focused) {
            pushOmniboxQuery(draft);
          }
        }}
        onFocus={(e) => {
          const currentVal = formatDisplayUrl(url);
          setFocused(true);
          setDraft(currentVal);
          requestAnimationFrame(() => e.target.select());
          if (currentVal.trim().length > 0) {
            pushOmniboxQuery(currentVal);
          }
        }}
        onBlur={() => {
          setFocused(false);
          window.setTimeout(() => sendCommand({ type: 'OmniboxClose' }), 90);
        }}
        onKeyDown={handleKeyDown}
        spellCheck={false}
        autoComplete="off"
        placeholder={`Search ${engName} or type a URL`}
        className="flex-1 h-full bg-transparent border-0 outline-none text-[13px] text-[var(--nv-fg)] placeholder:text-[var(--nv-fg-muted)] min-w-0"
      />

      {zoom !== 100 && (
        <button
          type="button"
          onClick={() => sendCommand({ type: 'Zoom', action: 'reset' })}
          title="Reset zoom to 100% (Ctrl+0)"
          className="text-[11px] text-[var(--nv-fg)] bg-[var(--nv-hover)] border border-[var(--nv-border)] rounded-full px-2 py-[1px] hover:bg-white/10 shrink-0"
        >
          {zoom}%
        </button>
      )}

      {!internal && (
        <button
          type="button"
          onClick={() => sendCommand({ type: 'ToggleBookmark' })}
          title="Bookmark this tab (Ctrl+D)"
          className={`w-6 h-6 rounded-full grid place-items-center transition-colors shrink-0 ${
            bookmarked
              ? 'text-[var(--nv-accent)]'
              : 'text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)]'
          }`}
        >
          <StarIcon filled={bookmarked} className="w-[14px] h-[14px]" />
        </button>
      )}

      <button
        type="button"
        onClick={() => sendCommand({ type: 'OpenInternal', page: 'settings' })}
        title={`Nuvora Shields ${settings.adblock_enabled ? 'Active' : 'Paused'} (${settings.trackers_blocked.toLocaleString()} blocked)`}
        className={`w-6 h-6 rounded-full grid place-items-center hover:bg-[var(--nv-hover)] transition-colors shrink-0 ${
          settings.adblock_enabled ? 'text-[#fb542b]' : 'text-[var(--nv-fg-muted)]'
        }`}
      >
        <ShieldIcon className="w-[14px] h-[14px]" />
      </button>
    </div>
  );
};
