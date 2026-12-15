import React, { useCallback, useEffect, useRef, useState } from 'react';
import { androidBrowser, subscribeLiveSuggestions } from '../../bridge/androidBridge';
import { nuvoraApi } from '../../bridge/api';
import { formatDisplayUrl, getFaviconUrl, isInternalUrl } from '../../bridge/ipc';
import type { AppSettings, SearchEngineId, SuggestionItem } from '../../types/browser';
import {
  ArrowLeftIcon,
  ClockIcon,
  CloseIcon,
  CopyIcon,
  GlobeIcon,
  SearchIcon,
  SettingsIcon,
  ShareIcon,
  StarIcon,
} from '../Icons';

interface MobileOmniboxSheetProps {
  currentUrl: string;
  currentTitle: string;
  isPrivate: boolean;
  settings: AppSettings;
  onSettingsChanged: (next: AppSettings) => void;
  onNavigate: (input: string) => void;
  onExecuteCommand: (command: string) => void;
  onClose: () => void;
}

const ENGINES: { id: SearchEngineId; label: string }[] = [
  { id: 'google', label: 'Google' },
  { id: 'duckduckgo', label: 'DuckDuckGo' },
  { id: 'brave', label: 'Brave' },
  { id: 'bing', label: 'Bing' },
];

export const MobileOmniboxSheet: React.FC<MobileOmniboxSheetProps> = ({
  currentUrl,
  currentTitle,
  isPrivate,
  settings,
  onSettingsChanged,
  onNavigate,
  onExecuteCommand,
  onClose,
}) => {
  const initialText = formatDisplayUrl(currentUrl);
  const [query, setQuery] = useState(initialText);
  const [suggestions, setSuggestions] = useState<SuggestionItem[]>([]);
  const [copied, setCopied] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const latestQueryRef = useRef(query);
  latestQueryRef.current = query;

  const loadSuggestions = useCallback(
    async (q: string) => {
      if (!settings.autocomplete) {
        setSuggestions([]);
        return;
      }
      try {
        const list = await nuvoraApi.getSuggestions(q);
        if (latestQueryRef.current === q) {
          setSuggestions(list);
        }
      } catch {
        // Ignore transient suggestion errors
      }
    },
    [settings.autocomplete]
  );

  useEffect(() => {
    const focusAndSelect = () => {
      const el = inputRef.current;
      if (el) {
        el.focus();
        el.select();
      }
    };
    focusAndSelect();
    const raf = requestAnimationFrame(focusAndSelect);
    const timer = window.setTimeout(focusAndSelect, 65);
    void loadSuggestions(initialText);
    return () => {
      cancelAnimationFrame(raf);
      window.clearTimeout(timer);
    };
  }, [initialText, loadSuggestions]);

  useEffect(() => {
    return subscribeLiveSuggestions(({ query: readyQuery, items }) => {
      if (latestQueryRef.current.trim().toLowerCase() === readyQuery.trim().toLowerCase()) {
        setSuggestions(items || []);
      }
    });
  }, []);

  const handleEngineSwitch = async (engineId: SearchEngineId) => {
    if (engineId === settings.search_engine) return;
    const next = { ...settings, search_engine: engineId };
    onSettingsChanged(next);
    await nuvoraApi.saveSettings(next);
    void loadSuggestions(query);
    inputRef.current?.focus();
  };

  const handlePick = (item: SuggestionItem) => {
    inputRef.current?.blur();
    if (item.command) {
      onExecuteCommand(item.command);
      return;
    }
    onNavigate(item.value);
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) return;
    inputRef.current?.blur();
    onNavigate(trimmed);
  };

  const handleCopyCurrent = async () => {
    try {
      await navigator.clipboard.writeText(currentUrl);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Fallback
    }
  };

  const hasActiveExternalPage = !isInternalUrl(currentUrl);
  const engineLabel = ENGINES.find((e) => e.id === settings.search_engine)?.label || 'Google';

  return (
    <div className="fixed inset-0 z-40 bg-[var(--nv-strip)] text-[var(--nv-fg)] flex flex-col select-none">
      {/* Top Omnibox Input Bar */}
      <div className="px-3 pt-2.5 pb-2 bg-[var(--nv-bar)] border-b border-[var(--nv-border-subtle)] flex flex-col gap-2">
        <form onSubmit={handleSubmit} className="flex items-center gap-2">
          <button
            type="button"
            onClick={onClose}
            aria-label="Back"
            className="w-10 h-10 rounded-xl grid place-items-center text-[var(--nv-fg-muted)] active:bg-[var(--nv-hover)] shrink-0"
          >
            <ArrowLeftIcon className="w-5 h-5" />
          </button>

          <div
            className={`flex-1 h-11 rounded-2xl border px-3.5 flex items-center gap-2.5 bg-[var(--nv-omni-focus)] ${
              isPrivate ? 'border-violet-400/70' : 'border-[var(--nv-accent)]'
            }`}
          >
            <SearchIcon className="w-4 h-4 text-[var(--nv-fg-muted)] shrink-0" />
            <input
              ref={inputRef}
              type="text"
              inputMode="text"
              enterKeyHint="go"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              value={query}
              onChange={(e) => {
                const next = e.target.value;
                setQuery(next);
                void loadSuggestions(next);
              }}
              placeholder={
                isPrivate
                  ? `Private search with ${engineLabel} or URL`
                  : `Search ${engineLabel} or type URL`
              }
              className="flex-1 h-full bg-transparent border-0 outline-none text-[14.5px] text-[var(--nv-fg)] placeholder:text-[var(--nv-fg-muted)] min-w-0"
            />
            {query.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  setQuery('');
                  void loadSuggestions('');
                  inputRef.current?.focus();
                }}
                aria-label="Clear input"
                className="w-7 h-7 rounded-full bg-white/8 grid place-items-center text-[var(--nv-fg-muted)] shrink-0"
              >
                <CloseIcon className="w-3.5 h-3.5" />
              </button>
            )}
          </div>
        </form>

        {/* Search Engine Selector Pills */}
        <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar px-1">
          <span className="text-[11px] text-[var(--nv-fg-muted)] mr-1 shrink-0">Search with:</span>
          {ENGINES.map((eng) => {
            const active = settings.search_engine === eng.id;
            return (
              <button
                key={eng.id}
                type="button"
                onClick={() => void handleEngineSwitch(eng.id)}
                className={`h-7 px-3 rounded-full text-[11.5px] font-medium shrink-0 transition-colors ${
                  active
                    ? 'bg-[var(--nv-accent)]/20 text-[var(--nv-accent)] border border-[var(--nv-accent)]/40'
                    : 'bg-[var(--nv-card)] text-[var(--nv-fg-muted)] border border-[var(--nv-border-subtle)]'
                }`}
              >
                {eng.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Active Page Quick Row (Copy / Share / Fill) */}
      {hasActiveExternalPage && (
        <div className="px-3.5 py-2.5 bg-[var(--nv-card)] border-b border-[var(--nv-border-subtle)] flex items-center gap-3">
          <div className="w-8 h-8 rounded-lg bg-white/5 grid place-items-center shrink-0">
            {getFaviconUrl(currentUrl) ? (
              <img src={getFaviconUrl(currentUrl)!} alt="" className="w-4 h-4 rounded-sm" />
            ) : (
              <GlobeIcon className="w-4 h-4 text-[var(--nv-fg-muted)]" />
            )}
          </div>
          <div
            onClick={() => {
              setQuery(currentUrl);
              inputRef.current?.focus();
            }}
            className="flex-1 min-w-0"
          >
            <div className="text-[13px] font-medium truncate">{currentTitle || currentUrl}</div>
            <div className="text-[11.5px] text-[var(--nv-fg-muted)] truncate">{currentUrl}</div>
          </div>
          <button
            type="button"
            onClick={() => void handleCopyCurrent()}
            className="h-9 px-2.5 rounded-xl bg-white/5 active:bg-white/10 text-[11.5px] flex items-center gap-1.5 text-[var(--nv-fg)] shrink-0"
          >
            <CopyIcon className="w-3.5 h-3.5" />
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
          <button
            type="button"
            onClick={() => void androidBrowser.shareCurrentPage()}
            aria-label="Share URL"
            className="w-9 h-9 rounded-xl bg-white/5 active:bg-white/10 grid place-items-center text-[var(--nv-fg)] shrink-0"
          >
            <ShareIcon className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* Suggestions List */}
      <div className="flex-1 overflow-y-auto px-2 py-2 flex flex-col gap-1">
        {suggestions.map((item, idx) => {
          const fav = item.value.startsWith('http') ? getFaviconUrl(item.value) : null;
          return (
            <button
              key={`${item.kind}-${item.title}-${idx}`}
              type="button"
              onClick={() => handlePick(item)}
              className="w-full min-h-[50px] px-3 py-2 rounded-xl flex items-center gap-3 text-left active:bg-[var(--nv-accent)]/15 transition-colors"
            >
              <div className="w-9 h-9 rounded-xl bg-[var(--nv-card)] border border-[var(--nv-border-subtle)] grid place-items-center shrink-0">
                {item.kind === 'search' ? (
                  <SearchIcon className="w-4 h-4 text-[var(--nv-fg-muted)]" />
                ) : item.kind === 'command' ? (
                  <SettingsIcon className="w-4 h-4 text-[var(--nv-accent)]" />
                ) : item.kind === 'bookmark' ? (
                  <StarIcon filled className="w-4 h-4 text-[var(--nv-accent)]" />
                ) : fav ? (
                  <img src={fav} alt="" className="w-4 h-4 rounded-[3px] object-contain" />
                ) : item.kind === 'history' ? (
                  <ClockIcon className="w-4 h-4 text-[var(--nv-fg-muted)]" />
                ) : (
                  <GlobeIcon className="w-4 h-4 text-[var(--nv-fg-muted)]" />
                )}
              </div>

              <div className="flex-1 min-w-0">
                <div className="text-[14px] font-medium text-[var(--nv-fg)] truncate">
                  {item.title}
                </div>
                <div className="text-[11.5px] text-[var(--nv-fg-muted)] truncate">
                  {item.subtitle}
                </div>
              </div>

              {item.kind === 'command' && (
                <span className="text-[10.5px] font-semibold px-2.5 py-1 rounded-full bg-[var(--nv-accent)]/15 text-[var(--nv-accent)] shrink-0">
                  Action
                </span>
              )}
              {item.kind === 'bookmark' && (
                <span className="text-[10.5px] px-2 py-0.5 rounded-full bg-white/6 text-[var(--nv-accent)] shrink-0">
                  Saved
                </span>
              )}
            </button>
          );
        })}

        {isPrivate && (
          <div className="mx-2 mt-3 rounded-xl bg-violet-500/10 border border-violet-400/20 px-3.5 py-2.5 text-[12px] text-violet-200">
            Private tab active — live remote search suggestions and history recording are paused.
          </div>
        )}
      </div>
    </div>
  );
};
