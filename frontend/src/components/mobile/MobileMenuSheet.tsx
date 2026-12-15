import React from 'react';
import { androidBrowser } from '../../bridge/androidBridge';
import { nuvoraApi } from '../../bridge/api';
import { isInternalUrl } from '../../bridge/ipc';
import type { BrowserState } from '../../types/browser';
import {
  ArrowRightIcon,
  BookmarkIcon,
  ClockIcon,
  CloseIcon,
  DownloadIcon,
  HomeIcon,
  PlusIcon,
  PrivateIcon,
  ReloadIcon,
  SettingsIcon,
  ShareIcon,
  ShieldIcon,
  StarIcon,
  TrashIcon,
} from '../Icons';

interface MobileMenuSheetProps {
  state: BrowserState;
  onClose: () => void;
  onOpenSection: (section: 'started' | 'history' | 'bookmarks' | 'downloads') => void;
  onSettingsUpdated: () => void;
}

export const MobileMenuSheet: React.FC<MobileMenuSheetProps> = ({
  state,
  onClose,
  onOpenSection,
  onSettingsUpdated,
}) => {
  const internal = isInternalUrl(state.url);
  const { settings } = state;

  const runAndClose = (fn: () => void) => {
    onClose();
    fn();
  };

  const toggleShields = async () => {
    const next = { ...settings, adblock_enabled: !settings.adblock_enabled };
    await nuvoraApi.saveSettings(next);
    onSettingsUpdated();
  };

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-40 bg-black/60 backdrop-blur-[2px] flex flex-col justify-end select-none"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="nv-pop-enter w-full max-w-[520px] mx-auto bg-[var(--nv-bar)] border-t border-x border-[var(--nv-border)] rounded-t-3xl px-4 pt-3 pb-5 text-[var(--nv-fg)] shadow-[0_-18px_48px_rgba(0,0,0,0.55)]"
      >
        {/* Drag Handle */}
        <div className="w-10 h-1 rounded-full bg-white/20 mx-auto mb-3.5" />

        {/* Quick Top Action Strip */}
        <div className="grid grid-cols-5 gap-2 pb-3.5 border-b border-[var(--nv-border-subtle)]">
          <QuickActionBtn
            icon={<ArrowRightIcon className="w-[18px] h-[18px]" />}
            label="Forward"
            disabled={!state.can_go_forward}
            onClick={() => runAndClose(() => void androidBrowser.goForward())}
          />
          <QuickActionBtn
            icon={
              state.loading ? (
                <CloseIcon className="w-[18px] h-[18px]" />
              ) : (
                <ReloadIcon className="w-[18px] h-[18px]" />
              )
            }
            label={state.loading ? 'Stop' : 'Reload'}
            onClick={() =>
              runAndClose(() =>
                state.loading ? void androidBrowser.stopLoading() : void androidBrowser.reload()
              )
            }
          />
          <QuickActionBtn
            icon={<StarIcon filled={state.bookmarked} className="w-[18px] h-[18px]" />}
            label={state.bookmarked ? 'Saved' : 'Bookmark'}
            disabled={internal}
            accent={state.bookmarked}
            onClick={() => runAndClose(() => void androidBrowser.toggleBookmark())}
          />
          <QuickActionBtn
            icon={<DownloadIcon className="w-[18px] h-[18px]" />}
            label="Save File"
            disabled={internal}
            onClick={() =>
              runAndClose(() => {
                if (!internal) void androidBrowser.requestDownload(state.url);
              })
            }
          />
          <QuickActionBtn
            icon={<ShareIcon className="w-[18px] h-[18px]" />}
            label="Share"
            disabled={internal}
            onClick={() => runAndClose(() => void androidBrowser.shareCurrentPage())}
          />
        </div>

        {/* Nuvora Shields Quick Toggle Card */}
        <div className="my-3 rounded-2xl bg-[var(--nv-card)] border border-[var(--nv-border-subtle)] px-3.5 py-3 flex items-center justify-between gap-3">
          <div className="flex items-center gap-3 min-w-0">
            <div
              className={`w-9 h-9 rounded-xl grid place-items-center shrink-0 ${
                settings.adblock_enabled
                  ? 'bg-[#fb542b]/15 text-[#fb6844]'
                  : 'bg-white/5 text-[var(--nv-fg-muted)]'
              }`}
            >
              <ShieldIcon className="w-[18px] h-[18px]" />
            </div>
            <div className="min-w-0">
              <div className="text-[13.5px] font-semibold">
                Nuvora Shields {settings.adblock_enabled ? 'Active' : 'Paused'}
              </div>
              <div className="text-[11.5px] text-[var(--nv-fg-muted)] truncate">
                {settings.trackers_blocked.toLocaleString()} ads &amp; trackers blocked
              </div>
            </div>
          </div>

          <button
            type="button"
            onClick={() => void toggleShields()}
            className={`h-8 px-3.5 rounded-full text-[12px] font-semibold transition-colors shrink-0 ${
              settings.adblock_enabled
                ? 'bg-[#fb542b]/20 text-[#fb7150] border border-[#fb542b]/35'
                : 'bg-white/10 text-[var(--nv-fg-muted)]'
            }`}
          >
            {settings.adblock_enabled ? 'Enabled' : 'Off'}
          </button>
        </div>

        {/* Menu List */}
        <div className="grid grid-cols-2 gap-2">
          <SheetMenuBtn
            icon={<PlusIcon className="w-4 h-4" />}
            label="New tab"
            onClick={() => runAndClose(() => void androidBrowser.createTab(undefined, false))}
          />
          <SheetMenuBtn
            icon={<PrivateIcon className="w-4 h-4 text-violet-300" />}
            label="New private tab"
            onClick={() => runAndClose(() => void androidBrowser.createTab(undefined, true))}
          />
          <SheetMenuBtn
            icon={<BookmarkIcon className="w-4 h-4" />}
            label="Bookmarks"
            onClick={() => runAndClose(() => onOpenSection('bookmarks'))}
          />
          <SheetMenuBtn
            icon={<ClockIcon className="w-4 h-4" />}
            label="History"
            onClick={() => runAndClose(() => onOpenSection('history'))}
          />
          <SheetMenuBtn
            icon={<DownloadIcon className="w-4 h-4" />}
            label="Downloads"
            onClick={() => runAndClose(() => onOpenSection('downloads'))}
          />
          <SheetMenuBtn
            icon={<HomeIcon className="w-4 h-4" />}
            label="New Tab Home"
            onClick={() => runAndClose(() => void androidBrowser.goHome())}
          />
          <SheetMenuBtn
            icon={<TrashIcon className="w-4 h-4 text-rose-300" />}
            label="Clear data"
            onClick={() =>
              runAndClose(() => {
                void nuvoraApi.clearBrowsingData({ history: true, cookies: true, cache: true });
              })
            }
          />
          <SheetMenuBtn
            icon={<SettingsIcon className="w-4 h-4" />}
            label="Settings"
            onClick={() => runAndClose(() => onOpenSection('started'))}
          />
        </div>
      </div>
    </div>
  );
};

const QuickActionBtn: React.FC<{
  icon: React.ReactNode;
  label: string;
  disabled?: boolean;
  accent?: boolean;
  onClick: () => void;
}> = ({ icon, label, disabled, accent, onClick }) => (
  <button
    type="button"
    disabled={disabled}
    onClick={onClick}
    className={`flex flex-col items-center justify-center gap-1.5 py-2 rounded-2xl transition-colors disabled:opacity-35 ${
      accent ? 'text-[var(--nv-accent)] bg-[var(--nv-accent)]/12' : 'active:bg-[var(--nv-hover)]'
    }`}
  >
    {icon}
    <span className="text-[11px] font-medium">{label}</span>
  </button>
);

const SheetMenuBtn: React.FC<{
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
}> = ({ icon, label, onClick }) => (
  <button
    type="button"
    onClick={onClick}
    className="h-11 px-3.5 rounded-xl bg-[var(--nv-card)] border border-[var(--nv-border-subtle)] active:bg-[var(--nv-hover)] flex items-center gap-2.5 text-[13px] font-medium text-left transition-colors"
  >
    {icon}
    <span className="truncate">{label}</span>
  </button>
);
