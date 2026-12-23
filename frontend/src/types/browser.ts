export type ThemeMode = 'dark' | 'midnight' | 'light';
export type BookmarksBarMode = 'newtab' | 'always' | 'never';
export type StartupMode = 'newtab' | 'continue' | 'custom';
export type SearchEngineId = 'google' | 'duckduckgo' | 'brave' | 'bing';

export interface AppSettings {
  profile_name: string;
  startup_mode: StartupMode;
  startup_urls: string;
  newtab_shows: 'dashboard' | 'blank';
  theme: ThemeMode;
  bookmarks_bar: BookmarksBarMode;
  show_tab_search: boolean;
  show_home_button: boolean;
  autocomplete: boolean;
  ac_history: boolean;
  ac_bookmarks: boolean;
  ac_quick_cmds: boolean;
  search_engine: SearchEngineId;
  vertical_tabs: boolean;
  hide_tab_close: boolean;
  middle_click_close: boolean;
  scrollable_tabs: boolean;
  tab_hover_mode: 'card' | 'none';
  inactive_tabs_dim: boolean;
  adblock_enabled: boolean;
  https_upgrade: boolean;
  strip_tracking: boolean;
  clear_on_exit: boolean;
  cookies_enabled?: boolean;
  third_party_cookies_blocked_in_private?: boolean;
  trackers_blocked: number;
  onboarding_completed: boolean;
  download_dir?: string;
}

export interface SuggestionItem {
  kind: 'search' | 'site' | 'command' | 'bookmark' | 'history';
  title: string;
  subtitle: string;
  value: string;
  command?: string;
}

export interface OmniboxState {
  items: SuggestionItem[];
  selected: number;
}

export interface DetectedBrowser {
  id: string;
  name: string;
  profile: string;
  bookmarks_count: number;
  has_history: boolean;
}

export interface ImportResult {
  ok: boolean;
  source_name?: string;
  bookmarks_imported?: number;
  history_imported?: number;
  error?: string;
}

export interface TabInfo {
  id: number;
  title: string;
  url: string;
  private: boolean;
  loading: boolean;
  progress?: number;
  can_go_back: boolean;
  can_go_forward: boolean;
}

export interface BookmarkItem {
  id: number;
  url: string;
  title: string;
  created_at?: number;
}

export interface HistoryItem {
  id: number;
  url: string;
  title: string;
  visited_at: number;
}

export interface DownloadItem {
  id: number;
  system_download_id: number;
  url: string;
  file_name: string;
  mime_type: string;
  status: 'pending' | 'running' | 'completed' | 'failed' | 'cancelled' | 'interrupted' | 'missing';
  bytes_downloaded?: number;
  bytes_total: number;
  error?: string | null;
  created_at: number;
  completed_at?: number | null;
  path?: string;
  checksum?: string | null;
  file_exists?: boolean;
  can_open?: boolean;
  can_show_in_folder?: boolean;
  can_retry?: boolean;
  requires_confirmation?: boolean;
}

export interface DownloadLocation {
  path: string;
  default_path: string;
  using_default: boolean;
  ok?: boolean;
  error?: string;
}

export interface DownloadActionResult {
  ok: boolean;
  error?: string | null;
}

export type PulsePermissionStatus = 'granted' | 'not_requested' | 'denied' | 'blocked';

export interface PulseSettings {
  enabled: boolean;
  news_enabled: boolean;
  updates_enabled: boolean;
  tips_enabled: boolean;
  announcements_enabled: boolean;
  frequency_hours: number;
  quiet_hours_enabled: boolean;
  quiet_start_minutes: number;
  quiet_end_minutes: number;
  daily_limit: number;
  permission: PulsePermissionStatus;
}

export interface BrowserVersionInfo {
  product: string;
  tagline: string;
  platform: 'desktop' | 'android';
  versionName: string;
  versionCode?: number;
  productionSigned?: boolean;
  webViewPackage?: string;
}

export interface UpdateCheckResult {
  ok: boolean;
  available: boolean;
  current_version: string;
  latest_version?: string;
  tag?: string;
  asset_name?: string;
  asset_url?: string;
  release_url?: string;
  error?: string;
}

export interface BrowserState {
  platform?: 'desktop' | 'android';
  version?: string;
  tabs: TabInfo[];
  active: number | null;
  url: string;
  title?: string;
  private: boolean;
  loading: boolean;
  progress?: number;
  can_go_back: boolean;
  can_go_forward: boolean;
  zoom: number;
  bookmarked: boolean;
  bookmarks: BookmarkItem[];
  downloads: DownloadItem[];
  show_bookmarks_bar: boolean;
  menu_open: boolean;
  maximized: boolean;
  settings: AppSettings;
}

export interface MenuState {
  zoom: number;
  history: HistoryItem[];
  resetSub?: boolean;
}

export type WindowAction =
  | 'min'
  | 'max'
  | 'close'
  | 'drag'
  | 'resize_n'
  | 'resize_nw'
  | 'resize_ne';

export type UiCommand =
  | { type: 'Ready' }
  | { type: 'Navigate'; input: string }
  | { type: 'Back' }
  | { type: 'Forward' }
  | { type: 'Reload' }
  | { type: 'Stop' }
  | { type: 'Home' }
  | { type: 'NewTab'; private: boolean }
  | { type: 'PreCloseTab'; id: number }
  | { type: 'CloseTab'; id: number }
  | { type: 'SwitchTab'; id: number }
  | { type: 'CycleTab'; delta: number }
  | { type: 'SelectTabIndex'; index: number }
  | { type: 'ReopenClosed' }
  | { type: 'FocusOmnibox' }
  | { type: 'OpenInternal'; page: 'settings' | 'history' | 'bookmarks' }
  | { type: 'ToggleBookmark' }
  | { type: 'DeleteBookmark'; id: number }
  | { type: 'ToggleBookmarksBar' }
  | { type: 'Zoom'; action: 'in' | 'out' | 'reset' }
  | { type: 'Fullscreen' }
  | { type: 'DevTools' }
  | { type: 'NewWindow' }
  | { type: 'Downloads' }
  | { type: 'DownloadPopup'; action: 'anchor' | 'toggle' | 'close' | 'toast_pause' | 'toast_resume'; x?: number; y?: number; width?: number }
  | { type: 'ClearData' }
  | { type: 'Print' }
  | { type: 'Menu'; action: 'toggle' | 'close' | 'expand' | 'collapse' }
  | { type: 'Window'; action: WindowAction }
  | { type: 'OmniboxUpdate'; query: string; x: number; y: number; width: number }
  | { type: 'OmniboxClose' }
  | { type: 'OmniboxMove'; delta: number }
  | { type: 'OmniboxPick'; index: number }
  | { type: 'OmniboxAccept'; fallback: string };
