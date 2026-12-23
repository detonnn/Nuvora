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
  DownloadActionResult,
  DownloadItem,
  DownloadLocation,
  HistoryItem,
  ImportResult,
  PulseSettings,
  SuggestionItem,
  UpdateCheckResult,
} from '../types/browser';
import { androidBrowser } from './androidBridge';
import { DEFAULT_SETTINGS } from './ipc';

const API_TOKEN_HEADER = 'X-Nuvora-Api-Token';

function desktopApiFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
  const token = typeof window !== 'undefined' ? window.__NUVORA_API_TOKEN : undefined;
  const headers = new Headers(init?.headers);
  if (token) headers.set(API_TOKEN_HEADER, token);
  return fetch(input, { ...init, headers });
}

export const nuvoraApi = {
  async getSettings(): Promise<AppSettings> {
    if (isAndroid()) {
      const cfg = await androidBrowser.getSettings();
      return { ...DEFAULT_SETTINGS, ...cfg };
    }
    const cfg = await desktopApiFetch('/api/settings').then((r) => r.json());
    return { ...DEFAULT_SETTINGS, ...cfg };
  },

  async saveSettings(next: AppSettings): Promise<AppSettings> {
    if (isAndroid()) {
      const saved = await androidBrowser.updateSettings(next);
      return { ...DEFAULT_SETTINGS, ...saved };
    }
    await desktopApiFetch('/api/settings', {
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
    return (await desktopApiFetch(`/api/suggest?q=${encodeURIComponent(query)}`).then((r) => r.json())) || [];
  },

  async getBookmarks(): Promise<BookmarkItem[]> {
    if (isAndroid()) {
      return (await androidBrowser.getBookmarks()) || [];
    }
    return (await desktopApiFetch('/api/bookmarks').then((r) => r.json())) || [];
  },

  async addBookmark(url: string, title: string): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.addBookmark(url, title);
      return;
    }
    await desktopApiFetch('/api/bookmarks/add', {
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
    await desktopApiFetch('/api/bookmarks/update', {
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
    await desktopApiFetch('/api/bookmarks/delete', { method: 'POST', body: String(id) });
  },

  async getHistory(query = ''): Promise<HistoryItem[]> {
    if (isAndroid()) {
      return query.trim()
        ? (await androidBrowser.searchHistory(query.trim())) || []
        : (await androidBrowser.getHistory()) || [];
    }
    const list: HistoryItem[] = (await desktopApiFetch('/api/history').then((r) => r.json())) || [];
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
    await desktopApiFetch('/api/history/delete', { method: 'POST', body: String(id) });
  },

  async clearHistory(): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.clearHistory();
      return;
    }
    await desktopApiFetch('/api/history/clear', { method: 'POST' });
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
      await desktopApiFetch('/api/history/clear', { method: 'POST' });
    }
  },

  async detectInstalledBrowsers(): Promise<DetectedBrowser[]> {
    if (isAndroid()) {
      return [];
    }
    return (await desktopApiFetch('/api/import/detect').then((r) => r.json())) || [];
  },

  async runBrowserImport(browserId: string, importHistory: boolean): Promise<ImportResult> {
    if (isAndroid()) {
      return { ok: false, error: 'Desktop profile scan is not applicable on Android.' };
    }
    return await desktopApiFetch('/api/import/run', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ browser_id: browserId, import_history: importHistory }),
    }).then((r) => r.json());
  },

  async importBookmarksHtml(html: string): Promise<ImportResult> {
    if (isAndroid()) {
      return await androidBrowser.importBookmarksHtml(html);
    }
    return await desktopApiFetch('/api/import/html', {
      method: 'POST',
      headers: { 'Content-Type': 'text/html; charset=utf-8' },
      body: html,
    }).then((r) => r.json());
  },

  async requestDefaultBrowser(): Promise<{ ok: boolean; error?: string }> {
    if (isAndroid()) {
      return await androidBrowser.requestDefaultBrowser();
    }
    return await desktopApiFetch('/api/system/default-browser', { method: 'POST' }).then((r) => r.json());
  },

  async getDownloads(): Promise<DownloadItem[]> {
    if (isAndroid()) {
      return (await androidBrowser.getDownloads()) || [];
    }
    return (await desktopApiFetch('/api/downloads').then((r) => r.json())) || [];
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
    await desktopApiFetch('/api/downloads/clear', { method: 'POST' });
  },

  async openDownloadsFolder(): Promise<DownloadActionResult> {
    if (isAndroid()) return { ok: false, error: 'Only available on desktop' };
    return await desktopApiFetch('/api/downloads/open-folder', { method: 'POST' }).then((r) => r.json());
  },

  async openDownloadFile(id: number, confirmed = false): Promise<DownloadActionResult> {
    if (isAndroid()) {
      return await androidBrowser.openDownloadFile(id);
    }
    return await desktopApiFetch('/api/downloads/open-file', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, confirm: confirmed }),
    }).then((r) => r.json());
  },

  async openDownloadWith(id: number): Promise<DownloadActionResult> {
    if (!isAndroid()) return { ok: false, error: 'Only available on Android' };
    return await androidBrowser.openDownloadWith(id);
  },

  async shareDownload(id: number): Promise<DownloadActionResult> {
    if (!isAndroid()) return { ok: false, error: 'Only available on Android' };
    return await androidBrowser.shareDownload(id);
  },

  async startDownloadDrag(id: number): Promise<DownloadActionResult> {
    if (isAndroid()) return { ok: false, error: 'Only available on desktop' };
    return await desktopApiFetch('/api/downloads/drag', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    }).then((r) => r.json());
  },

  async getDownloadIconBlobUrl(id: number): Promise<string | null> {
    if (!Number.isFinite(id) || id <= 0) return null;
    if (isAndroid()) {
      try {
        const res = await androidBrowser.getDownloadIcon(id);
        return res?.dataUrl || null;
      } catch {
        return null;
      }
    }
    try {
      const resp = await desktopApiFetch(`/api/downloads/icon?id=${encodeURIComponent(String(id))}`);
      if (!resp.ok) return null;
      const blob = await resp.blob();
      if (!blob || blob.size === 0) return null;
      return URL.createObjectURL(blob);
    } catch {
      return null;
    }
  },

  async showDownloadInFolder(id: number): Promise<DownloadActionResult> {
    if (isAndroid()) return { ok: false, error: 'Only available on desktop' };
    return await desktopApiFetch('/api/downloads/show-in-folder', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    }).then((r) => r.json());
  },

  async removeDownloadFromHistory(id: number): Promise<DownloadActionResult> {
    if (isAndroid()) {
      return await androidBrowser.removeDownload(id);
    }
    return await desktopApiFetch('/api/downloads/remove', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    }).then((r) => r.json());
  },

  async deleteDownloadFile(id: number): Promise<DownloadActionResult> {
    if (isAndroid()) return { ok: false, error: 'Only available on desktop' };
    return await desktopApiFetch('/api/downloads/delete-file', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, confirm: true }),
    }).then((r) => r.json());
  },

  async retryDownload(id: number): Promise<DownloadActionResult> {
    if (isAndroid()) {
      return await androidBrowser.retryDownload(id);
    }
    return await desktopApiFetch('/api/downloads/retry', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    }).then((r) => r.json());
  },

  async getDownloadsLocation(): Promise<DownloadLocation | null> {
    if (isAndroid()) return null;
    return await desktopApiFetch('/api/downloads/location').then((r) => r.json());
  },

  async setDownloadsLocation(path: string): Promise<DownloadLocation> {
    if (isAndroid()) return { path: '', default_path: '', using_default: true, ok: false, error: 'Only available on desktop' };
    return await desktopApiFetch('/api/downloads/location', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path }),
    }).then((r) => r.json());
  },

  async getBrowserVersion(): Promise<BrowserVersionInfo> {
    if (isAndroid()) {
      return await androidBrowser.getBrowserVersion();
    }
    return {
      product: 'Nuvora',
      tagline: 'Explore Beyond.',
      platform: 'desktop',
      versionName: '1.2.3',
    };
  },

  async checkForUpdates(): Promise<UpdateCheckResult> {
    if (isAndroid()) {
      return await androidBrowser.checkForUpdates();
    }
    return await desktopApiFetch('/api/update/check').then((r) => r.json());
  },

  async installUpdate(url: string, assetName = ''): Promise<DownloadActionResult> {
    if (isAndroid()) {
      return await androidBrowser.installUpdate(url);
    }
    return await desktopApiFetch('/api/update/install', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ url, asset_name: assetName }),
    }).then((r) => r.json());
  },

  navigateToUrl(url: string): void {
    if (isAndroid()) {
      void androidBrowser.navigate(url);
      return;
    }
    window.location.href = url;
  },

  async getPulseSettings(): Promise<PulseSettings> {
    if (!isAndroid()) {
      throw new Error('Nuvora Pulse is only available on Android');
    }
    return await androidBrowser.getPulseSettings();
  },

  async updatePulseSettings(next: PulseSettings): Promise<PulseSettings> {
    if (!isAndroid()) return next;
    return await androidBrowser.updatePulseSettings(next);
  },

  async sendPulseTestNotification(): Promise<{ ok: boolean; error?: string }> {
    if (!isAndroid()) return { ok: false, error: 'Nuvora Pulse is only available on Android' };
    return await androidBrowser.testPulseNotification();
  },

  async openPulseNotificationSettings(): Promise<void> {
    if (isAndroid()) {
      await androidBrowser.openPulseNotificationSettings();
    }
  },
};
