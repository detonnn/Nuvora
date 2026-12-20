import { useEffect, useState } from 'react';
import { isAndroid } from '../platform';
import type {
  AppSettings,
  BrowserState,
  MenuState,
  OmniboxState,
  TabInfo,
  UiCommand,
} from '../types/browser';
import { androidBrowser, subscribeAndroidState } from './androidBridge';

declare global {
  interface Window {
    ipc?: { postMessage: (msg: string) => void };
    render?: (state: BrowserState) => void;
    renderMenu?: (state: MenuState) => void;
    renderOmni?: (state: OmniboxState) => void;
    setOmniPreview?: (value: string) => void;
    focusUrl?: () => void;
    blurUrl?: () => void;
    animateClose?: (id: number) => void;
  }
}

export const DEFAULT_SETTINGS: AppSettings = {
  profile_name: 'Person 1',
  startup_mode: 'newtab',
  startup_urls: 'https://www.google.com',
  newtab_shows: 'dashboard',
  theme: 'dark',
  bookmarks_bar: 'newtab',
  show_tab_search: true,
  show_home_button: false,
  autocomplete: true,
  ac_history: true,
  ac_bookmarks: true,
  ac_quick_cmds: true,
  search_engine: 'google',
  vertical_tabs: false,
  hide_tab_close: false,
  middle_click_close: true,
  scrollable_tabs: false,
  tab_hover_mode: 'card',
  inactive_tabs_dim: true,
  adblock_enabled: true,
  https_upgrade: true,
  strip_tracking: true,
  clear_on_exit: false,
  trackers_blocked: 0,
  onboarding_completed: true,
  download_dir: '',
};

const INITIAL_STATE: BrowserState = {
  tabs: [],
  active: null,
  url: 'http://brows.internal/newtab',
  private: false,
  loading: false,
  can_go_back: false,
  can_go_forward: false,
  zoom: 100,
  bookmarked: false,
  bookmarks: [],
  downloads: [],
  show_bookmarks_bar: true,
  menu_open: false,
  maximized: false,
  settings: DEFAULT_SETTINGS,
};

export function sendCommand(cmd: UiCommand): void {
  if (window.ipc?.postMessage) {
    window.ipc.postMessage(JSON.stringify(cmd));
  }
}

export function useBrowserState(): BrowserState {
  const [state, setState] = useState<BrowserState>(INITIAL_STATE);

  useEffect(() => {
    const applyState = (incoming: BrowserState) => {
      setState({
        ...INITIAL_STATE,
        ...incoming,
        settings: { ...DEFAULT_SETTINGS, ...(incoming.settings || {}) },
      });
    };

    window.render = applyState;

    if (isAndroid()) {
      const unsub = subscribeAndroidState(applyState);
      void androidBrowser.ready().then(applyState).catch(() => {});
      return unsub;
    }

    sendCommand({ type: 'Ready' });
    return undefined;
  }, []);

  return state;
}

export function isNewTabUrl(u?: string): boolean {
  if (!u) return true;
  return (
    u === 'http://brows.internal/newtab' ||
    u === 'http://brows.internal/' ||
    u.startsWith('http://brows.internal/newtab?') ||
    u.startsWith('http://brows.newtab') ||
    u.startsWith('brows://newtab') ||
    u.startsWith('nuvora://newtab')
  );
}

export function isInternalUrl(u?: string): boolean {
  if (!u) return true;
  return u.startsWith('http://brows.internal') || isNewTabUrl(u);
}

export function formatDisplayUrl(u?: string): string {
  if (!u || isNewTabUrl(u)) return '';
  if (u.startsWith('http://brows.internal/')) {
    const page = u.slice('http://brows.internal/'.length).split('?')[0];
    return `nuvora://${page}`;
  }
  return u;
}

export function formatTabTitle(t: Pick<TabInfo, 'url' | 'title'>): string {
  if (isNewTabUrl(t.url)) return 'New Tab';
  if (t.url.startsWith('http://brows.internal/settings')) return 'Settings';
  if (t.url.startsWith('http://brows.internal/history')) return 'History';
  if (t.url.startsWith('http://brows.internal/bookmarks')) return 'Bookmarks';
  if (t.url.startsWith('http://brows.internal/downloads')) return 'Downloads';
  return t.title || formatDisplayUrl(t.url) || 'New Tab';
}

export function extractDomainLabel(u?: string): string {
  if (!u || isNewTabUrl(u)) return '';
  if (u.startsWith('http://brows.internal/')) {
    const page = u.slice('http://brows.internal/'.length).split('?')[0];
    return `nuvora://${page}`;
  }
  try {
    const host = new URL(u).hostname;
    return host.replace(/^www\./i, '') || u;
  } catch {
    return u;
  }
}

export function getFaviconUrl(u?: string): string | null {
  if (!u || isInternalUrl(u)) return null;
  try {
    const host = new URL(u).hostname;
    if (!host) return null;
    return `https://www.google.com/s2/favicons?domain=${encodeURIComponent(host)}&sz=64`;
  } catch {
    return null;
  }
}
