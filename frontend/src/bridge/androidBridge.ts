/**
 * Typed, token-authenticated React <-> Kotlin communication layer for Nuvora Mobile (Android).
 *
 * Security invariants:
 * - Only available inside Nuvora's trusted local UI WebView (`https://appassets.nuvora.internal`).
 * - Attaches `window.__NUVORA_SESSION_TOKEN` to every structured RPC envelope.
 * - Handles asynchronous JSON responses, timeouts, live state pushes, and Android back events.
 */
import type {
  AppSettings,
  BookmarkItem,
  BrowserState,
  BrowserVersionInfo,
  DownloadItem,
  HistoryItem,
  ImportResult,
  PulseSettings,
  SuggestionItem,
  UpdateCheckResult,
} from '../types/browser';

export type AndroidBridgeAction =
  | 'ready'
  | 'getTabState'
  | 'setOverlayExpanded'
  | 'createTab'
  | 'closeTab'
  | 'closeAllTabs'
  | 'switchTab'
  | 'navigate'
  | 'goBack'
  | 'goForward'
  | 'reload'
  | 'stopLoading'
  | 'goHome'
  | 'setPrivateMode'
  | 'openSettings'
  | 'getSuggestions'
  | 'getBookmarks'
  | 'addBookmark'
  | 'updateBookmark'
  | 'removeBookmark'
  | 'toggleBookmark'
  | 'importBookmarksHtml'
  | 'getHistory'
  | 'searchHistory'
  | 'removeHistoryItem'
  | 'clearHistory'
  | 'clearBrowsingData'
  | 'getSettings'
  | 'updateSettings'
  | 'completeOnboarding'
  | 'requestDefaultBrowser'
  | 'requestDownload'
  | 'getDownloads'
  | 'getDownloadIcon'
  | 'openDownloadFile'
  | 'openDownloadWith'
  | 'shareDownload'
  | 'removeDownload'
  | 'retryDownload'
  | 'clearDownloads'
  | 'shareCurrentPage'
  | 'getBrowserVersion'
  | 'checkForUpdates'
  | 'installUpdate'
  | 'getPulseSettings'
  | 'updatePulseSettings'
  | 'testPulseNotification'
  | 'openPulseNotificationSettings';

interface BridgeResponseEnvelope<T = unknown> {
  requestId: string;
  ok: boolean;
  data?: T;
  error?: string;
}

interface PendingCall {
  resolve: (val: unknown) => void;
  reject: (err: Error) => void;
  timer: number;
}

declare global {
  interface Window {
    __nuvoraResolve?: (envelope: BridgeResponseEnvelope) => void;
    __nuvoraPushState?: (state: BrowserState) => void;
    __nuvoraLiveSuggestions?: (payload: { query: string; items: SuggestionItem[] }) => void;
    __nuvoraHandleBack?: () => boolean;
    __nuvoraPulseState?: (settings: PulseSettings) => void;
  }
}

const pendingCalls = new Map<string, PendingCall>();
const stateListeners = new Set<(state: BrowserState) => void>();
const liveSuggestionListeners = new Set<(payload: { query: string; items: SuggestionItem[] }) => void>();
const pulseSettingsListeners = new Set<(settings: PulseSettings) => void>();
let backInterceptor: (() => boolean) | null = null;
let latestAndroidState: BrowserState | null = null;
let reqSeq = 0;
let globalsInstalled = false;

function ensureBridgeGlobals(): void {
  if (globalsInstalled || typeof window === 'undefined') return;
  globalsInstalled = true;

  window.__nuvoraResolve = (envelope: BridgeResponseEnvelope) => {
    if (!envelope || typeof envelope.requestId !== 'string') return;
    const entry = pendingCalls.get(envelope.requestId);
    if (!entry) return;
    pendingCalls.delete(envelope.requestId);
    window.clearTimeout(entry.timer);
    if (envelope.ok) {
      entry.resolve(envelope.data);
    } else {
      entry.reject(new Error(envelope.error || 'Android bridge operation failed'));
    }
  };

  window.__nuvoraPushState = (incoming: BrowserState) => {
    latestAndroidState = incoming;
    window.render?.(incoming);
    for (const listener of stateListeners) {
      listener(incoming);
    }
  };

  window.__nuvoraLiveSuggestions = (payload) => {
    if (!payload || typeof payload.query !== 'string') return;
    for (const listener of liveSuggestionListeners) {
      listener(payload);
    }
  };

  window.__nuvoraHandleBack = () => {
    if (backInterceptor) {
      return backInterceptor();
    }
    return false;
  };

  window.__nuvoraPulseState = (settings) => {
    if (!settings) return;
    for (const listener of pulseSettingsListeners) {
      listener(settings);
    }
  };
}

export function invokeAndroidBridge<T = unknown>(
  action: AndroidBridgeAction,
  payload: Record<string, unknown> = {},
  timeoutMs = 8000
): Promise<T> {
  ensureBridgeGlobals();

  return new Promise<T>((resolve, reject) => {
    const nativeObj = window.NuvoraAndroid;
    if (!nativeObj || typeof nativeObj.postMessage !== 'function') {
      reject(new Error('NuvoraAndroid native bridge is unavailable'));
      return;
    }

    const requestId = `nv_${Date.now()}_${++reqSeq}`;
    const token = window.__NUVORA_SESSION_TOKEN || '';

    const timer = window.setTimeout(() => {
      if (pendingCalls.has(requestId)) {
        pendingCalls.delete(requestId);
        reject(new Error(`Bridge call '${action}' timed out`));
      }
    }, timeoutMs);

    pendingCalls.set(requestId, {
      resolve: (val) => resolve(val as T),
      reject,
      timer,
    });

    try {
      nativeObj.postMessage(
        JSON.stringify({
          requestId,
          token,
          action,
          payload,
        })
      );
    } catch (err) {
      pendingCalls.delete(requestId);
      window.clearTimeout(timer);
      reject(err instanceof Error ? err : new Error(String(err)));
    }
  });
}

export function subscribeAndroidState(listener: (state: BrowserState) => void): () => void {
  ensureBridgeGlobals();
  stateListeners.add(listener);
  if (latestAndroidState) {
    listener(latestAndroidState);
  }
  return () => {
    stateListeners.delete(listener);
  };
}

export function subscribeLiveSuggestions(
  listener: (payload: { query: string; items: SuggestionItem[] }) => void
): () => void {
  ensureBridgeGlobals();
  liveSuggestionListeners.add(listener);
  return () => {
    liveSuggestionListeners.delete(listener);
  };
}

export function setAndroidBackHandler(handler: (() => boolean) | null): void {
  ensureBridgeGlobals();
  backInterceptor = handler;
}

export function subscribePulseSettings(listener: (settings: PulseSettings) => void): () => void {
  ensureBridgeGlobals();
  pulseSettingsListeners.add(listener);
  return () => {
    pulseSettingsListeners.delete(listener);
  };
}

/**
 * Strongly typed convenience facade for Nuvora Mobile native operations.
 */
export const androidBrowser = {
  ready: () => invokeAndroidBridge<BrowserState>('ready'),
  getTabState: () => invokeAndroidBridge<BrowserState>('getTabState'),
  setOverlayExpanded: (expanded: boolean, focusInput = false) =>
    invokeAndroidBridge<{ expanded: boolean }>('setOverlayExpanded', { expanded, focusInput }),
  createTab: (url?: string, isPrivate = false) =>
    invokeAndroidBridge<{ tabId: number }>('createTab', { url: url || '', private: isPrivate }),
  closeTab: (id: number) => invokeAndroidBridge<{ closed: boolean }>('closeTab', { id }),
  closeAllTabs: (privateOnly = false) =>
    invokeAndroidBridge<{ ok: boolean }>('closeAllTabs', { privateOnly }),
  switchTab: (id: number) => invokeAndroidBridge<{ switched: boolean }>('switchTab', { id }),
  navigate: (input: string, tabId?: number) =>
    invokeAndroidBridge<{ ok: boolean }>(
      'navigate',
      typeof tabId === 'number' ? { input, tabId } : { input }
    ),
  goBack: () => invokeAndroidBridge<{ handled: boolean }>('goBack'),
  goForward: () => invokeAndroidBridge<{ handled: boolean }>('goForward'),
  reload: () => invokeAndroidBridge<{ ok: boolean }>('reload'),
  stopLoading: () => invokeAndroidBridge<{ ok: boolean }>('stopLoading'),
  goHome: () => invokeAndroidBridge<{ ok: boolean }>('goHome'),
  setPrivateMode: (isPrivate: boolean) =>
    invokeAndroidBridge<{ tabId: number; private: boolean }>('setPrivateMode', {
      private: isPrivate,
    }),
  openSettings: (section?: 'started' | 'history' | 'bookmarks' | 'downloads') =>
    invokeAndroidBridge<{ route: string }>('openSettings', { section: section || 'started' }),
  getSuggestions: (query: string) =>
    invokeAndroidBridge<SuggestionItem[]>('getSuggestions', { query }),
  getBookmarks: () => invokeAndroidBridge<BookmarkItem[]>('getBookmarks'),
  addBookmark: (url: string, title: string) =>
    invokeAndroidBridge<BookmarkItem>('addBookmark', { url, title }),
  updateBookmark: (id: number, title: string, url: string) =>
    invokeAndroidBridge<{ updated: boolean }>('updateBookmark', { id, title, url }),
  removeBookmark: (id: number) =>
    invokeAndroidBridge<{ deleted: boolean }>('removeBookmark', { id }),
  toggleBookmark: (url?: string, title?: string) =>
    invokeAndroidBridge<{ bookmarked: boolean }>('toggleBookmark', {
      ...(url ? { url } : {}),
      ...(title ? { title } : {}),
    }),
  importBookmarksHtml: (html: string) =>
    invokeAndroidBridge<ImportResult>('importBookmarksHtml', { html }),
  getHistory: (limit = 200) => invokeAndroidBridge<HistoryItem[]>('getHistory', { limit }),
  searchHistory: (query: string, limit = 200) =>
    invokeAndroidBridge<HistoryItem[]>('searchHistory', { query, limit }),
  removeHistoryItem: (id: number) =>
    invokeAndroidBridge<{ deleted: boolean }>('removeHistoryItem', { id }),
  clearHistory: () => invokeAndroidBridge<{ ok: boolean }>('clearHistory'),
  clearBrowsingData: (opts?: { history?: boolean; cookies?: boolean; cache?: boolean }) =>
    invokeAndroidBridge<{ ok: boolean }>('clearBrowsingData', {
      history: opts?.history ?? true,
      cookies: opts?.cookies ?? true,
      cache: opts?.cache ?? true,
    }),
  getSettings: () => invokeAndroidBridge<AppSettings>('getSettings'),
  updateSettings: (settings: AppSettings) =>
    invokeAndroidBridge<AppSettings>('updateSettings', settings as unknown as Record<string, unknown>),
  completeOnboarding: () => invokeAndroidBridge<AppSettings>('completeOnboarding'),
  requestDefaultBrowser: () => invokeAndroidBridge<{ ok: boolean }>('requestDefaultBrowser'),
  requestDownload: (url: string) => invokeAndroidBridge<DownloadItem>('requestDownload', { url }),
  getDownloads: () => invokeAndroidBridge<DownloadItem[]>('getDownloads'),
  getDownloadIcon: (id: number) =>
    invokeAndroidBridge<{ dataUrl: string | null }>('getDownloadIcon', { id }),
  openDownloadFile: (id: number) =>
    invokeAndroidBridge<{ ok: boolean; error?: string }>('openDownloadFile', { id }),
  openDownloadWith: (id: number) =>
    invokeAndroidBridge<{ ok: boolean; error?: string }>('openDownloadWith', { id }),
  shareDownload: (id: number) =>
    invokeAndroidBridge<{ ok: boolean; error?: string }>('shareDownload', { id }),
  removeDownload: (id: number) =>
    invokeAndroidBridge<{ ok: boolean }>('removeDownload', { id }),
  retryDownload: (id: number) =>
    invokeAndroidBridge<{ ok: boolean; error?: string }>('retryDownload', { id }),
  clearDownloads: () => invokeAndroidBridge<{ ok: boolean }>('clearDownloads'),
  shareCurrentPage: () => invokeAndroidBridge<{ ok: boolean }>('shareCurrentPage'),
  getBrowserVersion: () => invokeAndroidBridge<BrowserVersionInfo>('getBrowserVersion'),
  checkForUpdates: () => invokeAndroidBridge<UpdateCheckResult>('checkForUpdates', {}, 15000),
  installUpdate: (url: string) =>
    invokeAndroidBridge<{ ok: boolean; error?: string }>('installUpdate', { url }),
  getPulseSettings: () => invokeAndroidBridge<PulseSettings>('getPulseSettings'),
  updatePulseSettings: (settings: PulseSettings) =>
    invokeAndroidBridge<PulseSettings>(
      'updatePulseSettings',
      settings as unknown as Record<string, unknown>
    ),
  testPulseNotification: () =>
    invokeAndroidBridge<{ ok: boolean; error?: string }>('testPulseNotification'),
  openPulseNotificationSettings: () =>
    invokeAndroidBridge<{ ok: boolean }>('openPulseNotificationSettings'),
};
