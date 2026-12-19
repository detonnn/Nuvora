import React, { useCallback, useEffect, useState } from 'react';
import { androidBrowser, setAndroidBackHandler } from '../../bridge/androidBridge';
import { nuvoraApi } from '../../bridge/api';
import { isInternalUrl, isNewTabUrl, useBrowserState } from '../../bridge/ipc';
import type { AppSettings } from '../../types/browser';
import { NewTabPage } from '../NewTabPage';
import { SettingsPanel, type SectionId } from '../SettingsPanel';
import { MobileBottomBar } from './MobileBottomBar';
import { MobileMenuSheet } from './MobileMenuSheet';
import { MobileOmniboxSheet } from './MobileOmniboxSheet';
import { MobileOnboarding } from './MobileOnboarding';
import { MobileTabSwitcher } from './MobileTabSwitcher';

type MobileOverlay = 'none' | 'omnibox' | 'tabs' | 'menu';

function resolveInternalSection(url: string): SectionId | null {
  if (url.startsWith('http://brows.internal/history')) return 'history';
  if (url.startsWith('http://brows.internal/bookmarks')) return 'bookmarks';
  if (url.startsWith('http://brows.internal/downloads')) return 'downloads';
  if (url.startsWith('http://brows.internal/settings')) return 'started';
  return null;
}

export const MobileBrowserShell: React.FC = () => {
  const state = useBrowserState();
  const [overlay, setOverlay] = useState<MobileOverlay>('none');
  const [localSettings, setLocalSettings] = useState<AppSettings>(state.settings);
  const [onboardingDismissed, setOnboardingDismissed] = useState(false);

  useEffect(() => {
    setLocalSettings(state.settings);
  }, [state.settings]);

  const showOnboarding =
    !onboardingDismissed && state.tabs.length > 0 && state.settings.onboarding_completed === false;

  // Keep Kotlin's UI WebView viewport height synchronized:
  // expanded (`MATCH_PARENT`) when showing any overlay or onboarding; compact (`56dp`) when browsing a website.
  useEffect(() => {
    const shouldExpand = overlay !== 'none' || showOnboarding;
    const shouldFocusInput = overlay === 'omnibox';
    void androidBrowser.setOverlayExpanded(shouldExpand, shouldFocusInput).catch(() => {});
  }, [overlay, showOnboarding]);

  // Register Android hardware/gesture back interceptor for open mobile sheets
  useEffect(() => {
    setAndroidBackHandler(() => {
      if (overlay !== 'none') {
        setOverlay('none');
        return true;
      }
      return false;
    });
    return () => setAndroidBackHandler(null);
  }, [overlay]);

  const handleNavigate = useCallback((input: string) => {
    setOverlay('none');
    void androidBrowser.navigate(input);
  }, []);

  const handleExecuteQuickCommand = useCallback((cmd: string) => {
    setOverlay('none');
    if (cmd === 'open:settings') {
      void androidBrowser.openSettings('started');
    } else if (cmd === 'open:history') {
      void androidBrowser.openSettings('history');
    } else if (cmd === 'open:bookmarks') {
      void androidBrowser.openSettings('bookmarks');
    } else if (cmd === 'open:downloads' || cmd === 'downloads') {
      void androidBrowser.openSettings('downloads');
    } else if (cmd === 'newp') {
      void androidBrowser.createTab(undefined, true);
    } else if (cmd === 'clear:data') {
      void nuvoraApi.clearBrowsingData({ history: true, cookies: true, cache: true });
    }
  }, []);

  const handleCompleteOnboarding = async () => {
    setOnboardingDismissed(true);
    try {
      const updated = await nuvoraApi.completeOnboarding(localSettings);
      setLocalSettings(updated);
    } catch {
      // Ignore
    }
  };

  const themeClass =
    localSettings.theme === 'midnight'
      ? 'theme-midnight'
      : localSettings.theme === 'light'
      ? 'theme-light'
      : '';

  const internal = isInternalUrl(state.url);
  const newTab = isNewTabUrl(state.url);
  const settingsSection = resolveInternalSection(state.url);

  return (
    <div
      className={`w-full h-full flex flex-col justify-end overflow-hidden ${themeClass}`}
      style={{ background: internal || overlay !== 'none' ? 'var(--nv-strip)' : 'transparent' }}
    >
      {/* Internal Browser Pages (New Tab, Settings, Bookmarks, History, Downloads) */}
      {internal && (
        <div className="flex-1 min-h-0 w-full overflow-y-auto">
          {newTab ? (
            <NewTabPage onMobileOpenOmnibox={() => setOverlay('omnibox')} />
          ) : (
            <SettingsPanel
              key={settingsSection || 'started'}
              initialSection={settingsSection || 'started'}
            />
          )}
        </div>
      )}

      {/* Ergonomic One-Handed Bottom Address & Navigation Bar */}
      <MobileBottomBar
        state={{ ...state, settings: localSettings }}
        onOpenOmnibox={() => setOverlay('omnibox')}
        onOpenTabs={() => setOverlay('tabs')}
        onOpenMenu={() => setOverlay('menu')}
      />

      {/* Full-Screen Overlays & Bottom Sheets */}
      {overlay === 'omnibox' && (
        <MobileOmniboxSheet
          currentUrl={state.url}
          currentTitle={state.title || ''}
          isPrivate={state.private}
          settings={localSettings}
          onSettingsChanged={setLocalSettings}
          onNavigate={handleNavigate}
          onExecuteCommand={handleExecuteQuickCommand}
          onClose={() => setOverlay('none')}
        />
      )}

      {overlay === 'tabs' && (
        <MobileTabSwitcher
          tabs={state.tabs}
          activeId={state.active}
          isCurrentPrivate={state.private}
          onSelectTab={(id) => {
            setOverlay('none');
            void androidBrowser.switchTab(id);
          }}
          onCloseTab={(id) => void androidBrowser.closeTab(id)}
          onNewTab={(priv) => {
            setOverlay('none');
            void androidBrowser.createTab(undefined, priv);
          }}
          onCloseAll={(privOnly) => void androidBrowser.closeAllTabs(privOnly)}
          onClose={() => setOverlay('none')}
        />
      )}

      {overlay === 'menu' && (
        <MobileMenuSheet
          state={{ ...state, settings: localSettings }}
          onClose={() => setOverlay('none')}
          onOpenSection={(sec) => void androidBrowser.openSettings(sec)}
          onSettingsUpdated={() => void androidBrowser.getTabState()}
        />
      )}

      {showOnboarding && <MobileOnboarding onComplete={() => void handleCompleteOnboarding()} />}
    </div>
  );
};
