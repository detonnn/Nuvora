import React, { useState } from 'react';
import {
  extractDomainLabel,
  formatTabTitle,
  getFaviconUrl,
  isInternalUrl,
} from '../../bridge/ipc';
import type { TabInfo } from '../../types/browser';
import { CloseIcon, GlobeIcon, PlusIcon, PrivateIcon, TrashIcon } from '../Icons';

interface MobileTabSwitcherProps {
  tabs: TabInfo[];
  activeId: number | null;
  isCurrentPrivate: boolean;
  onSelectTab: (id: number) => void;
  onCloseTab: (id: number) => void;
  onNewTab: (isPrivate: boolean) => void;
  onCloseAll: (privateOnly: boolean) => void;
  onClose: () => void;
}

export const MobileTabSwitcher: React.FC<MobileTabSwitcherProps> = ({
  tabs,
  activeId,
  isCurrentPrivate,
  onSelectTab,
  onCloseTab,
  onNewTab,
  onCloseAll,
  onClose,
}) => {
  const [privateView, setPrivateView] = useState(isCurrentPrivate);
  const [closingIds, setClosingIds] = useState<Set<number>>(new Set());

  const animateCloseTab = (id: number) => {
    setClosingIds((prev) => {
      if (prev.has(id)) return prev;
      const next = new Set(prev);
      next.add(id);
      return next;
    });
    window.setTimeout(() => {
      setClosingIds((prev) => {
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
      onCloseTab(id);
    }, 145);
  };

  const normalTabs = tabs.filter((t) => !t.private);
  const privateTabs = tabs.filter((t) => t.private);
  const visibleTabs = privateView ? privateTabs : normalTabs;

  return (
    <div className="fixed inset-0 z-40 bg-[var(--nv-strip)] text-[var(--nv-fg)] flex flex-col select-none">
      {/* Top Segmented Mode Switcher */}
      <header className="px-4 py-3 bg-[var(--nv-bar)] border-b border-[var(--nv-border-subtle)] flex items-center justify-between gap-3">
        <div className="flex-1 flex items-center bg-[var(--nv-omni)] p-1 rounded-2xl border border-[var(--nv-border-subtle)] max-w-[300px]">
          <button
            type="button"
            onClick={() => setPrivateView(false)}
            className={`flex-1 h-9 rounded-xl text-[12.5px] font-semibold transition-colors ${
              !privateView
                ? 'bg-[var(--nv-card)] text-[var(--nv-fg)] shadow-sm'
                : 'text-[var(--nv-fg-muted)]'
            }`}
          >
            Tabs ({normalTabs.length})
          </button>
          <button
            type="button"
            onClick={() => setPrivateView(true)}
            className={`flex-1 h-9 rounded-xl text-[12.5px] font-semibold flex items-center justify-center gap-1.5 transition-colors ${
              privateView
                ? 'bg-violet-500/25 text-violet-200 border border-violet-400/30'
                : 'text-[var(--nv-fg-muted)]'
            }`}
          >
            <PrivateIcon className="w-3.5 h-3.5" />
            <span>Private ({privateTabs.length})</span>
          </button>
        </div>

        {visibleTabs.length > 0 && (
          <button
            type="button"
            onClick={() => onCloseAll(privateView)}
            title="Close listed tabs"
            className="h-9 px-3 rounded-xl bg-white/5 active:bg-rose-500/20 text-[12px] text-[var(--nv-fg-muted)] active:text-rose-300 flex items-center gap-1.5 shrink-0"
          >
            <TrashIcon className="w-3.5 h-3.5" />
            <span>Close all</span>
          </button>
        )}
      </header>

      {/* Card Grid */}
      <div className="flex-1 overflow-y-auto p-3.5">
        {visibleTabs.length === 0 ? (
          <div className="h-full flex flex-col items-center justify-center text-center px-6 gap-3">
            <div
              className={`w-14 h-14 rounded-2xl grid place-items-center ${
                privateView
                  ? 'bg-violet-500/15 text-violet-300 border border-violet-400/25'
                  : 'bg-[var(--nv-card)] text-[var(--nv-fg-muted)] border border-[var(--nv-border)]'
              }`}
            >
              <PrivateIcon className="w-6 h-6" />
            </div>
            <div className="text-[15px] font-semibold">
              {privateView ? 'No Private Tabs Open' : 'No Open Tabs'}
            </div>
            <p className="text-[12.5px] text-[var(--nv-fg-muted)] max-w-[280px] leading-relaxed">
              {privateView
                ? 'Pages viewed in private tabs are not saved to Nuvora browsing history or search suggestions.'
                : 'Open a new tab to start exploring the web with Nuvora Shields.'}
            </p>
            <button
              type="button"
              onClick={() => onNewTab(privateView)}
              className={`mt-1 h-10 px-5 rounded-full font-semibold text-[13px] flex items-center gap-2 ${
                privateView
                  ? 'bg-violet-400 text-[#111218]'
                  : 'bg-[var(--nv-accent)] text-[#111218]'
              }`}
            >
              <PlusIcon className="w-4 h-4" />
              <span>{privateView ? 'New Private Tab' : 'New Tab'}</span>
            </button>
          </div>
        ) : (
          <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
            {visibleTabs.map((tab) => {
              const isActive = tab.id === activeId;
              const title = formatTabTitle(tab);
              const domain = extractDomainLabel(tab.url) || 'nuvora://newtab';
              const fav = getFaviconUrl(tab.url);
              const internal = isInternalUrl(tab.url);

              const isClosing = closingIds.has(tab.id);

              return (
                <div
                  key={tab.id}
                  onClick={() => {
                    if (!isClosing) onSelectTab(tab.id);
                  }}
                  className={`nv-pop-enter rounded-2xl border overflow-hidden flex flex-col justify-between h-[156px] bg-[var(--nv-card)] transition-all duration-150 ${
                    isClosing
                      ? 'opacity-0 scale-90 pointer-events-none'
                      : 'opacity-100 active:scale-[0.98]'
                  } ${
                    isActive
                      ? tab.private
                        ? 'border-violet-400 ring-2 ring-violet-400/35'
                        : 'border-[var(--nv-accent)] ring-2 ring-[var(--nv-accent)]/30'
                      : 'border-[var(--nv-border)]'
                  }`}
                >
                  {/* Card Header */}
                  <div className="h-10 px-3 flex items-center gap-2 border-b border-[var(--nv-border-subtle)] bg-[var(--nv-bar)]/70">
                    <div className="w-5 h-5 rounded-md grid place-items-center shrink-0">
                      {internal ? (
                        <img src="/logo.png" alt="" className="w-4 h-4 object-contain" />
                      ) : fav ? (
                        <img src={fav} alt="" className="w-4 h-4 rounded-[3px] object-contain" />
                      ) : (
                        <GlobeIcon className="w-3.5 h-3.5 text-[var(--nv-fg-muted)]" />
                      )}
                    </div>
                    <span className="flex-1 text-[12px] font-semibold truncate">{title}</span>
                    <button
                      type="button"
                      aria-label={`Close ${title}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        animateCloseTab(tab.id);
                      }}
                      className="w-8 h-8 -mr-1.5 rounded-lg grid place-items-center text-[var(--nv-fg-muted)] active:bg-white/10"
                    >
                      <CloseIcon className="w-3.5 h-3.5" />
                    </button>
                  </div>

                  {/* Card Preview Body */}
                  <div className="flex-1 p-3 flex flex-col justify-between bg-gradient-to-b from-transparent to-black/20">
                    <div className="flex items-center gap-2">
                      {tab.private && (
                        <span className="text-[10px] font-semibold px-2 py-0.5 rounded-full bg-violet-500/20 text-violet-300 border border-violet-400/25">
                          Private
                        </span>
                      )}
                      {isActive && (
                        <span className="text-[10px] font-semibold px-2 py-0.5 rounded-full bg-[var(--nv-accent)]/20 text-[var(--nv-accent)]">
                          Active
                        </span>
                      )}
                    </div>

                    <div>
                      <div className="text-[12.5px] font-medium text-[var(--nv-fg)] line-clamp-2 leading-snug">
                        {title}
                      </div>
                      <div className="text-[11px] text-[var(--nv-fg-muted)] truncate mt-0.5">
                        {domain}
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Bottom One-Handed Action Bar */}
      <footer className="h-[56px] px-4 bg-[var(--nv-bar)] border-t border-[var(--nv-border-subtle)] flex items-center justify-between gap-3">
        <button
          type="button"
          onClick={() => onNewTab(privateView)}
          className={`h-11 px-5 rounded-full font-semibold text-[13.5px] flex items-center gap-2 transition-colors ${
            privateView
              ? 'bg-violet-400 active:bg-violet-300 text-[#101116]'
              : 'bg-[var(--nv-accent)] active:bg-[#b8c4fd] text-[#101116]'
          }`}
        >
          <PlusIcon className="w-4 h-4" />
          <span>{privateView ? 'New Private Tab' : 'New Tab'}</span>
        </button>

        <button
          type="button"
          onClick={onClose}
          className="h-11 px-5 rounded-full bg-[var(--nv-card)] border border-[var(--nv-border)] text-[13.5px] font-medium text-[var(--nv-fg)] active:bg-[var(--nv-hover)]"
        >
          Done
        </button>
      </footer>
    </div>
  );
};
