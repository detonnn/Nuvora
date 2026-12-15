import React from 'react';
import { androidBrowser } from '../../bridge/androidBridge';
import { extractDomainLabel, isInternalUrl, isNewTabUrl } from '../../bridge/ipc';
import type { BrowserState } from '../../types/browser';
import {
  ArrowLeftIcon,
  CloseIcon,
  HomeIcon,
  LockIcon,
  MoreVerticalIcon,
  PrivateIcon,
  ReloadIcon,
  SearchIcon,
  ShieldIcon,
} from '../Icons';

interface MobileBottomBarProps {
  state: BrowserState;
  onOpenOmnibox: () => void;
  onOpenTabs: () => void;
  onOpenMenu: () => void;
}

export const MobileBottomBar: React.FC<MobileBottomBarProps> = ({
  state,
  onOpenOmnibox,
  onOpenTabs,
  onOpenMenu,
}) => {
  const isNewTab = isNewTabUrl(state.url);
  const internal = isInternalUrl(state.url);
  const domainText = extractDomainLabel(state.url);
  const progress = typeof state.progress === 'number' ? state.progress : state.loading ? 35 : 100;
  const tabCount = Math.max(1, state.tabs.length);

  return (
    <nav
      aria-label="Mobile Browser Navigation"
      className="relative w-full h-[62px] px-2.5 bg-[var(--nv-bar)] border-t border-[var(--nv-border)] flex items-center gap-1.5 select-none shrink-0 touch-manipulation"
    >
      {/* Top Edge Loading Progress Bar */}
      {state.loading && (
        <div className="absolute inset-x-0 top-0 h-[2px] bg-white/5 overflow-hidden">
          <div
            className={`h-full transition-all duration-150 ${
              state.private ? 'bg-violet-400' : 'bg-[var(--nv-accent)]'
            }`}
            style={{ width: `${Math.max(8, Math.min(100, progress))}%` }}
          />
        </div>
      )}

      {/* Back Button */}
      <button
        type="button"
        disabled={!state.can_go_back && isNewTab}
        onClick={() => {
          if (state.can_go_back) {
            void androidBrowser.goBack();
          } else if (!isNewTab) {
            void androidBrowser.goHome();
          }
        }}
        aria-label="Back"
        className="w-11 h-11 rounded-xl grid place-items-center text-[var(--nv-fg)] disabled:opacity-30 active:bg-[var(--nv-hover)] active:scale-95 transition-transform shrink-0"
      >
        <ArrowLeftIcon className="w-[18px] h-[18px]" />
      </button>

      {/* Home Button */}
      {state.settings.show_home_button && !isNewTab && (
        <button
          type="button"
          onClick={() => void androidBrowser.goHome()}
          aria-label="Home"
          className="w-10 h-10 rounded-xl grid place-items-center text-[var(--nv-fg-muted)] active:bg-[var(--nv-hover)] shrink-0"
        >
          <HomeIcon className="w-[17px] h-[17px]" />
        </button>
      )}

      {/* One-Handed Address / Omnibox Trigger Pill */}
      <div
        onClick={onOpenOmnibox}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') onOpenOmnibox();
        }}
        className={`flex-1 h-[42px] min-w-0 rounded-2xl border px-3 flex items-center gap-2 bg-[var(--nv-omni)] active:bg-[var(--nv-omni-focus)] active:scale-[0.99] transition-all ${
          state.private ? 'border-violet-400/45' : 'border-[var(--nv-border)]'
        }`}
      >
        <span className="shrink-0 grid place-items-center">
          {state.private ? (
            <PrivateIcon className="w-4 h-4 text-violet-300" />
          ) : internal ? (
            <SearchIcon className="w-4 h-4 text-[var(--nv-fg-muted)]" />
          ) : state.settings.adblock_enabled ? (
            <ShieldIcon className="w-4 h-4 text-[#fb542b]" />
          ) : (
            <LockIcon className="w-3.5 h-3.5 text-emerald-400" />
          )}
        </span>

        <span
          className={`flex-1 text-[13.5px] truncate ${
            isNewTab ? 'text-[var(--nv-fg-muted)]' : 'text-[var(--nv-fg)] font-medium'
          }`}
        >
          {isNewTab
            ? state.private
              ? 'Private search or type URL'
              : 'Search or type URL'
            : domainText}
        </span>

        {!internal && (
          <button
            type="button"
            aria-label={state.loading ? 'Stop loading' : 'Reload page'}
            onClick={(e) => {
              e.stopPropagation();
              if (state.loading) void androidBrowser.stopLoading();
              else void androidBrowser.reload();
            }}
            className="w-7 h-7 -mr-1 rounded-full grid place-items-center text-[var(--nv-fg-muted)] active:bg-white/10 shrink-0"
          >
            {state.loading ? (
              <CloseIcon className="w-3.5 h-3.5" />
            ) : (
              <ReloadIcon className="w-3.5 h-3.5" />
            )}
          </button>
        )}
      </div>

      {/* Tab Switcher Counter Pill */}
      <button
        type="button"
        onClick={onOpenTabs}
        aria-label={`${tabCount} open tabs`}
        className="w-11 h-11 rounded-xl grid place-items-center active:bg-[var(--nv-hover)] active:scale-95 transition-transform shrink-0"
      >
        <span
          className={`min-w-[22px] h-[22px] px-1 rounded-[7px] border-[1.8px] text-[11.5px] font-bold grid place-items-center leading-none ${
            state.private
              ? 'border-violet-400 text-violet-300 bg-violet-500/10'
              : 'border-[var(--nv-fg)] text-[var(--nv-fg)]'
          }`}
        >
          {tabCount > 99 ? '99+' : tabCount}
        </span>
      </button>

      {/* Menu Trigger */}
      <button
        type="button"
        onClick={onOpenMenu}
        aria-label="Browser menu"
        className="w-11 h-11 rounded-xl grid place-items-center text-[var(--nv-fg)] active:bg-[var(--nv-hover)] active:scale-95 transition-transform shrink-0"
      >
        <MoreVerticalIcon className="w-5 h-5" />
      </button>
    </nav>
  );
};
