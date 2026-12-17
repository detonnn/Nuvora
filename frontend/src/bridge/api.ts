/**
 * Unified cross-platform data & settings client for shared React surfaces
 * (`NewTabPage`, `SettingsPanel`, `WelcomeModal`, `MobileOnboarding`).
 *
 * - On Windows Desktop: communicates with Rust's `brows://` HTTP custom protocol (`/api/*`).
 * - On Android Mobile: communicates through the typed, token-authenticated `androidBrowser` bridge.
 */
import { isAndroid } from '../platform';
import type {
  AppSettings,
  BookmarkItem,
  BrowserVersionInfo,
  DetectedBrowser,
  DownloadItem,
  HistoryItem,
  ImportResult,
  SuggestionItem,
} from '../types/browser';
import { androidBrowser } from './androidBridge';
import { DEFAULT_SETTINGS } from './ipc';

export const nuvoraApi = {
  async getSettings(): Promise<AppSettings> {
    if (isAndroid()) {
      const cfg = await androidBrowser.getSettings();
      return { ...DEFAULT_SETTINGS, ...cfg };
    }
    const cfg = await fetch('/api/settings').then((r) => r.json());
    return { ...DEFAULT_SETTINGS, ...cfg };
  },

  async saveSettings(next: AppSettings): Promise<AppSettings> {
    if (isAndroid()) {
      const saved = await androidBrowser.updateSettings(next);
      return { ...DEFAULT_SETTINGS, ...saved };
    }
    await fetch('/api/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(next),
    });
    return next;
  },

  async completeOnboarding(current: AppSettings): Promise<AppSettings> {
    if (isAndroid()) {
      const updated = await androidBrowser.completeOnboarding();
      return { ...DEFAULT_SETTINGS, ...updated };
    }
    const next = { ...current, onboarding_completed: true };
    await this.saveSettings(next);
    return next;
  },

  async getSuggestions(query: string): Promise<SuggestionItem[]> {
    if (isAndroid()) {
      return (await androidBrowser.getSuggestions(query)) || [];
    }
    return (await fetch(`/api/suggest?q=${encodeURIComponent(query)}`).then((r) => r.json())) || [];
  },

  async getBookmarks(): Promise<BookmarkItem[]> {
    if (isAndroid()) {
      return (await androidBrowser.getBookmarks()) || [];
    }
    return (await fetch('/api/bookmarks').then((r) => r.json())) || [];
  },

  async addBookmark(url: string, title: string): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.addBookmark(url, title);
      return;
    }
    await fetch('/api/bookmarks/add', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ url, title }),
    });
  },

  async updateBookmark(id: number, title: string, url: string): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.updateBookmark(id, title, url);
      return;
    }
    await fetch('/api/bookmarks/update', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, title, url }),
    });
  },

  async deleteBookmark(id: number): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.removeBookmark(id);
      return;
    }
    await fetch('/api/bookmarks/delete', { method: 'POST', body: String(id) });
  },

  async getHistory(query = ''): Promise<HistoryItem[]> {
    if (isAndroid()) {
      return query.trim()
        ? (await androidBrowser.searchHistory(query.trim())) || []
        : (await androidBrowser.getHistory()) || [];
    }
    const list: HistoryItem[] = (await fetch('/api/history').then((r) => r.json())) || [];
    const q = query.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      (h) => h.title.toLowerCase().includes(q) || h.url.toLowerCase().includes(q)
    );
  },

  async deleteHistoryItem(id: number): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.removeHistoryItem(id);
      return;
    }
    await fetch('/api/history/delete', { method: 'POST', body: String(id) });
  },

  async clearHistory(): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.clearHistory();
      return;
    }
    await fetch('/api/history/clear', { method: 'POST' });
  },

  async clearBrowsingData(opts?: {
    history?: boolean;
    cookies?: boolean;
    cache?: boolean;
  }): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.clearBrowsingData(opts);
      return;
    }
    if (opts?.history !== false) {
      await fetch('/api/history/clear', { method: 'POST' });
    }
  },

  async detectInstalledBrowsers(): Promise<DetectedBrowser[]> {
    if (isAndroid()) {
      return [];
    }
    return (await fetch('/api/import/detect').then((r) => r.json())) || [];
  },

  async runBrowserImport(browserId: string, importHistory: boolean): Promise<ImportResult> {
    if (isAndroid()) {
      return { ok: false, error: 'Desktop profile scan is not applicable on Android.' };
    }
    return await fetch('/api/import/run', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ browser_id: browserId, import_history: importHistory }),
    }).then((r) => r.json());
  },

  async importBookmarksHtml(html: string): Promise<ImportResult> {
    if (isAndroid()) {
      return await androidBrowser.importBookmarksHtml(html);
    }
    return await fetch('/api/import/html', {
      method: 'POST',
      headers: { 'Content-Type': 'text/html; charset=utf-8' },
      body: html,
    }).then((r) => r.json());
  },

  async requestDefaultBrowser(): Promise<{ ok: boolean; error?: string }> {
    if (isAndroid()) {
      return await androidBrowser.requestDefaultBrowser();
    }
    return await fetch('/api/system/default-browser', { method: 'POST' }).then((r) => r.json());
  },

  async getDownloads(): Promise<DownloadItem[]> {
    if (isAndroid()) {
      return (await androidBrowser.getDownloads()) || [];
    }
    return (await fetch('/api/downloads').then((r) => r.json())) || [];
  },

  async requestDownload(url: string): Promise<DownloadItem | null> {
    if (isAndroid()) {
      return await androidBrowser.requestDownload(url);
    }
    return null;
  },

  async clearDownloads(): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.clearDownloads();
      return;
    }
    await fetch('/api/downloads/clear', { method: 'POST' });
  },

  async openDownloadsFolder(): Promise<void> {
    if (isAndroid()) return;
    await fetch('/api/downloads/open-folder', { method: 'POST' });
  },

  async getBrowserVersion(): Promise<BrowserVersionInfo> {
    if (isAndroid()) {
      return await androidBrowser.getBrowserVersion();
    }
    return {
      product: 'Nuvora',
      tagline: 'Explore Beyond.',
      platform: 'desktop',
      versionName: '1.0.0',
    };
  },

  navigateToUrl(url: string): void {
    if (isAndroid()) {
      void androidBrowser.navigate(url);
      return;
    }
    window.location.href = url;
  },
};
