import React, { useCallback, useEffect, useState } from 'react';
import { subscribePulseSettings } from '../bridge/androidBridge';
import { nuvoraApi } from '../bridge/api';
import { DEFAULT_SETTINGS, getFaviconUrl } from '../bridge/ipc';
import { isAndroid } from '../platform';
import type {
  AppSettings,
  BookmarkItem,
  BrowserVersionInfo,
  DownloadItem,
  DownloadLocation,
  HistoryItem,
  PulsePermissionStatus,
  PulseSettings,
  UpdateCheckResult,
} from '../types/browser';
import { FileTypeIcon } from './FileTypeIcon';
import {
  BookmarkIcon,
  ClockIcon,
  CloseIcon,
  ContrastIcon,
  DownloadIcon,
  EditIcon,
  SearchIcon,
  ShieldIcon,
  UserIcon,
  WindowCardIcon,
} from './Icons';
import { WelcomeModal } from './WelcomeModal';

export type SectionId =
  | 'started'
  | 'appearance'
  | 'tabs'
  | 'privacy'
  | 'pulse'
  | 'history'
  | 'bookmarks'
  | 'downloads';

const minutesToTimeValue = (mins: number): string => {
  const clamped = Math.max(0, Math.min(1439, Math.floor(mins)));
  return `${String(Math.floor(clamped / 60)).padStart(2, '0')}:${String(clamped % 60).padStart(2, '0')}`;
};

const timeValueToMinutes = (value: string): number => {
  const [hours, minutes] = value.split(':').map(Number);
  if (!Number.isFinite(hours) || !Number.isFinite(minutes)) return 0;
  return Math.max(0, Math.min(1439, hours * 60 + minutes));
};

const pulsePermissionText = (status: PulsePermissionStatus): string => {
  if (status === 'granted') return 'Allowed — Nuvora can post notifications';
  if (status === 'blocked') return 'Blocked in Android system settings';
  if (status === 'denied') return 'Permission denied — enable it in Android system settings';
  return 'Not requested yet — enable Nuvora Pulse to allow notifications';
};

const formatDownloadBytes = (bytes?: number): string => {
  const n = typeof bytes === 'number' && Number.isFinite(bytes) ? Math.max(0, bytes) : 0;
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10 * 1024 ? 1 : 0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
};

const downloadSourceLabel = (url: string): string => {
  try {
    const parsed = new URL(url);
    return parsed.hostname.replace(/^www\./i, '') || url;
  } catch {
    return url;
  }
};

const downloadDayLabel = (createdAt: number): string => {
  const date = new Date((createdAt || 0) * 1000);
  if (Number.isNaN(date.getTime())) return 'Unknown date';
  const now = new Date();
  const startOfDay = (d: Date) =>
    new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((startOfDay(now) - startOfDay(date)) / 86400000);
  if (diffDays === 0) return 'Today';
  if (diffDays === 1) return 'Yesterday';
  return date.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
};

const downloadStatusText = (dl: DownloadItem, pct: number | null): string => {
  if (dl.status === 'completed') return dl.file_exists === false ? 'File missing' : 'Completed';
  if (dl.status === 'failed') return 'Failed';
  if (dl.status === 'cancelled') return 'Cancelled';
  if (dl.status === 'interrupted') return 'Interrupted';
  if (dl.status === 'missing') return 'File missing';
  if (dl.status === 'pending') return 'Pending';
  return pct !== null ? `${pct}%` : 'Downloading';
};

const copyTextToClipboard = async (text: string): Promise<boolean> => {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {}
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  } catch {
    return false;
  }
};

export const SettingsPanel: React.FC<{ initialSection?: SectionId }> = ({
  initialSection = 'started',
}) => {
  const mobile = isAndroid();
  const [activeTab, setActiveTab] = useState<SectionId>(initialSection);
  const [cfg, setCfg] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [search, setSearch] = useState('');

  // History state (with search)
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [historySearch, setHistorySearch] = useState('');

  // Bookmarks state (with Add + Edit + Remove)
  const [bookmarks, setBookmarks] = useState<BookmarkItem[]>([]);
  const [bmTitle, setBmTitle] = useState('');
  const [bmUrl, setBmUrl] = useState('');
  const [editingBmId, setEditingBmId] = useState<number | null>(null);
  const [editBmTitle, setEditBmTitle] = useState('');
  const [editBmUrl, setEditBmUrl] = useState('');

  // Downloads state
  const [downloads, setDownloads] = useState<DownloadItem[]>([]);
  const [manualDownloadUrl, setManualDownloadUrl] = useState('');
  const [downloadSearch, setDownloadSearch] = useState('');
  const [downloadLocation, setDownloadLocation] = useState<DownloadLocation | null>(null);
  const [downloadDirInput, setDownloadDirInput] = useState('');
  const [confirmDownloadAction, setConfirmDownloadAction] = useState<{
    id: number;
    kind: 'delete' | 'open-exe';
  } | null>(null);

  // Browser version metadata
  const [versionInfo, setVersionInfo] = useState<BrowserVersionInfo | null>(null);
  const [updateState, setUpdateState] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);

  // Nuvora Pulse (Android only)
  const [pulse, setPulse] = useState<PulseSettings | null>(null);

  const [importModalOpen, setImportModalOpen] = useState(false);
  const [toastMsg, setToastMsg] = useState<string | null>(null);

  const showToast = (msg: string) => {
    setToastMsg(msg);
    window.setTimeout(() => setToastMsg((cur) => (cur === msg ? null : cur)), 1700);
  };

  const loadHistory = useCallback(async (q = '') => {
    try {
      const list = await nuvoraApi.getHistory(q);
      setHistory(list);
    } catch {}
  }, []);

  const loadBookmarks = useCallback(async () => {
    try {
      const list = await nuvoraApi.getBookmarks();
      setBookmarks(list);
    } catch {}
  }, []);

  const loadDownloads = useCallback(async () => {
    try {
      const list = await nuvoraApi.getDownloads();
      setDownloads(list);
    } catch {}
  }, []);

  const loadDownloadsLocation = useCallback(async () => {
    if (isAndroid()) return;
    try {
      const loc = await nuvoraApi.getDownloadsLocation();
      if (loc) {
        setDownloadLocation(loc);
        setDownloadDirInput(loc.using_default ? '' : loc.path);
      }
    } catch {}
  }, []);

  const loadPulse = useCallback(async () => {
    if (!isAndroid()) return;
    try {
      setPulse(await nuvoraApi.getPulseSettings());
    } catch {}
  }, []);

  useEffect(() => {
    setActiveTab(initialSection);
  }, [initialSection]);

  useEffect(() => {
    nuvoraApi
      .getSettings()
      .then((d) => setCfg(d))
      .catch(() => {});
    nuvoraApi
      .getBrowserVersion()
      .then((v) => setVersionInfo(v))
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (activeTab === 'history') void loadHistory(historySearch);
    if (activeTab === 'bookmarks') void loadBookmarks();
    if (activeTab === 'downloads') {
      void loadDownloads();
      if (!mobile) void loadDownloadsLocation();
    }
    if (activeTab === 'pulse') void loadPulse();
  }, [activeTab, historySearch, loadHistory, loadBookmarks, loadDownloads, loadDownloadsLocation, loadPulse, mobile]);

  useEffect(() => {
    if (!mobile) return undefined;
    void loadPulse();
    const unsubscribe = subscribePulseSettings((next) => setPulse(next));
    const onFocus = () => void loadPulse();
    window.addEventListener('focus', onFocus);
    return () => {
      unsubscribe();
      window.removeEventListener('focus', onFocus);
    };
  }, [mobile, loadPulse]);

  // Poll live progress while active; poll gently otherwise so background downloads appear.
  const hasActiveDownloads = downloads.some(
    (d) => d.status === 'running' || d.status === 'pending'
  );
  useEffect(() => {
    if (activeTab !== 'downloads') return undefined;
    const id = window.setInterval(() => {
      void loadDownloads();
    }, hasActiveDownloads ? 600 : 1500);
    return () => window.clearInterval(id);
  }, [activeTab, hasActiveDownloads, loadDownloads]);

  const updateCfg = async (patch: Partial<AppSettings>) => {
    const next = { ...cfg, ...patch };
    setCfg(next);
    await nuvoraApi.saveSettings(next);
    showToast('Settings updated');
  };

  const updatePulse = async (patch: Partial<PulseSettings>) => {
    if (!pulse) return;
    const next = { ...pulse, ...patch };
    setPulse(next);
    try {
      setPulse(await nuvoraApi.updatePulseSettings(next));
    } catch {
      showToast('Could not update Nuvora Pulse');
    }
  };

  const sendPulseTest = async () => {
    try {
      const res = await nuvoraApi.sendPulseTestNotification();
      showToast(res.ok ? 'Test notification sent' : res.error || 'Could not send notification');
    } catch {
      showToast('Could not send notification');
    }
  };

  const saveDownloadLocation = async (e: React.FormEvent) => {
    e.preventDefault();
    const res = await nuvoraApi.setDownloadsLocation(downloadDirInput.trim());
    if (res.ok) {
      setDownloadLocation(res);
      setDownloadDirInput(res.using_default ? '' : res.path);
      setCfg((prev) => ({ ...prev, download_dir: res.using_default ? '' : res.path }));
      showToast(res.using_default ? 'Using system Downloads folder' : 'Download folder updated');
    } else {
      showToast(res.error || 'Invalid download folder');
    }
  };

  const handleOpenDownload = async (dl: DownloadItem) => {
    if (dl.requires_confirmation) {
      setConfirmDownloadAction({ id: dl.id, kind: 'open-exe' });
      return;
    }
    setConfirmDownloadAction(null);
    const res = await nuvoraApi.openDownloadFile(dl.id);
    showToast(res.ok ? 'Opened file' : res.error || 'Could not open file');
    void loadDownloads();
  };

  const handleOpenDownloadWith = async (dl: DownloadItem) => {
    const res = await nuvoraApi.openDownloadWith(dl.id);
    if (!res.ok) showToast(res.error || 'Could not open chooser');
  };

  const handleShareDownload = async (dl: DownloadItem) => {
    const res = await nuvoraApi.shareDownload(dl.id);
    if (!res.ok) showToast(res.error || 'Could not share file');
  };

  const beginDesktopDownloadDrag = (dl: DownloadItem, ev: React.MouseEvent) => {
    if (mobile || ev.button !== 0) return;
    if (dl.status !== 'completed' || !dl.file_exists) return;
    if (ev.target instanceof Element && ev.target.closest('button, input, a')) return;
    ev.preventDefault();
    const startX = ev.clientX;
    const startY = ev.clientY;
    let fired = false;
    const onMove = (me: MouseEvent) => {
      if ((me.buttons & 1) === 0) {
        window.removeEventListener('mousemove', onMove);
        return;
      }
      if (!fired && Math.hypot(me.clientX - startX, me.clientY - startY) >= 5) {
        fired = true;
        window.removeEventListener('mousemove', onMove);
        void nuvoraApi.startDownloadDrag(dl.id).then((res) => {
          if (!res.ok) showToast(res.error || 'Could not drag file');
        });
      }
    };
    const onUp = () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  };

  const handleShowInFolder = async (dl: DownloadItem) => {
    const res = await nuvoraApi.showDownloadInFolder(dl.id);
    showToast(res.ok ? res.error || 'Shown in folder' : res.error || 'Could not show in folder');
    void loadDownloads();
  };

  const handleCopyDownloadUrl = async (dl: DownloadItem) => {
    const ok = await copyTextToClipboard(dl.url);
    showToast(ok ? 'Download URL copied' : 'Could not copy URL');
  };

  const handleRemoveDownload = async (dl: DownloadItem) => {
    setConfirmDownloadAction(null);
    const res = await nuvoraApi.removeDownloadFromHistory(dl.id);
    showToast(res.ok ? 'Removed from history (file kept)' : res.error || 'Could not remove download');
    void loadDownloads();
  };

  const handleDeleteDownload = async (dl: DownloadItem) => {
    setConfirmDownloadAction(null);
    const res = await nuvoraApi.deleteDownloadFile(dl.id);
    showToast(res.ok ? 'File deleted' : res.error || 'Could not delete file');
    void loadDownloads();
  };

  const handleRetryDownload = async (dl: DownloadItem) => {
    const res = await nuvoraApi.retryDownload(dl.id);
    showToast(res.ok ? 'Retrying download' : res.error || 'Could not retry download');
    void loadDownloads();
    if (res.ok) {
      window.setTimeout(() => void loadDownloads(), 700);
    }
  };

  const clearAllHistory = async () => {
    await nuvoraApi.clearHistory();
    showToast('Browsing history cleared');
    void loadHistory(historySearch);
  };

  const clearAllBrowsingData = async () => {
    await nuvoraApi.clearBrowsingData({ history: true, cookies: true, cache: true });
    showToast('Cleared history, cookies & cached site data');
    void loadHistory(historySearch);
  };

  const handleAddBookmark = async (e: React.FormEvent) => {
    e.preventDefault();
    const title = bmTitle.trim();
    let url = bmUrl.trim();
    if (!title || !url) return;
    if (!/^https?:\/\//i.test(url)) url = `https://${url}`;
    await nuvoraApi.addBookmark(url, title);
    setBmTitle('');
    setBmUrl('');
    showToast('Bookmark saved');
    void loadBookmarks();
  };

  const startEditBookmark = (b: BookmarkItem) => {
    setEditingBmId(b.id);
    setEditBmTitle(b.title);
    setEditBmUrl(b.url);
  };

  const handleSaveEditBookmark = async (e: React.FormEvent) => {
    e.preventDefault();
    if (editingBmId === null) return;
    let url = editBmUrl.trim();
    const title = editBmTitle.trim();
    if (!url) return;
    if (!/^https?:\/\//i.test(url)) url = `https://${url}`;
    await nuvoraApi.updateBookmark(editingBmId, title || url, url);
    setEditingBmId(null);
    showToast('Bookmark updated');
    void loadBookmarks();
  };

  const handleManualDownload = async (e: React.FormEvent) => {
    e.preventDefault();
    const url = manualDownloadUrl.trim();
    if (!url) return;
    try {
      await nuvoraApi.requestDownload(url);
      setManualDownloadUrl('');
      showToast('Download started');
      void loadDownloads();
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Download failed');
    }
  };

  const openTargetUrl = (e: React.MouseEvent, url: string) => {
    if (mobile) {
      e.preventDefault();
      nuvoraApi.navigateToUrl(url);
    }
  };

  const q = search.trim().toLowerCase();
  const matchesQuery = (text: string) => !q || text.toLowerCase().includes(q);
  const showSec = (sec: SectionId) => {
    if (mobile && sec === 'tabs') return false;
    if (sec === 'pulse') return mobile && (!!q || activeTab === 'pulse');
    if (q) {
      return sec !== 'history' && sec !== 'bookmarks' && sec !== 'downloads';
    }
    return activeTab === sec;
  };

  const pageTitle =
    activeTab === 'history'
      ? 'History'
      : activeTab === 'bookmarks'
      ? 'Bookmarks'
      : activeTab === 'downloads'
      ? 'Downloads'
      : 'Settings';

  return (
    <div className="min-h-full bg-[#0e0f12] text-[#e4e6eb] text-[13.5px]">
      {/* Header */}
      <header
        className={`sticky top-0 z-10 bg-[#121318] border-b border-[#22252e] ${
          mobile
            ? 'px-4 py-2.5 flex flex-col gap-2.5'
            : 'h-14 flex items-center justify-between px-7'
        }`}
      >
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 text-[16px] font-semibold text-[#f3f4f6]">
            <img src="/logo.png" alt="Nuvora" className="w-[22px] h-[22px]" />
            <span>{pageTitle}</span>
          </div>

          <div
            className={`${
              mobile ? 'flex-1 max-w-[220px] h-8 px-3' : 'w-[340px] h-9 px-3.5'
            } rounded-full bg-[#1a1c23] border border-[#2c303b] focus-within:border-[#a5b4fc] flex items-center gap-2 transition-colors`}
          >
            <SearchIcon className="w-[14px] h-[14px] text-[#8b919e] shrink-0" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search settings"
              autoComplete="off"
              className="flex-1 bg-transparent border-0 outline-none text-[#f3f4f6] text-[12.5px] min-w-0"
            />
          </div>
        </div>

        {/* Mobile Horizontal Section Switcher */}
        {mobile && (
          <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar pb-0.5">
            <MobilePill
              active={activeTab === 'started'}
              label="General"
              onClick={() => {
                setSearch('');
                setActiveTab('started');
              }}
            />
            <MobilePill
              active={activeTab === 'appearance'}
              label="Appearance"
              onClick={() => {
                setSearch('');
                setActiveTab('appearance');
              }}
            />
            <MobilePill
              active={activeTab === 'privacy'}
              label="Shields & Privacy"
              onClick={() => {
                setSearch('');
                setActiveTab('privacy');
              }}
            />
            <MobilePill
              active={activeTab === 'pulse'}
              label="Nuvora Pulse"
              onClick={() => {
                setSearch('');
                setActiveTab('pulse');
              }}
            />
            <MobilePill
              active={activeTab === 'bookmarks'}
              label="Bookmarks"
              onClick={() => {
                setSearch('');
                setActiveTab('bookmarks');
              }}
            />
            <MobilePill
              active={activeTab === 'history'}
              label="History"
              onClick={() => {
                setSearch('');
                setActiveTab('history');
              }}
            />
            <MobilePill
              active={activeTab === 'downloads'}
              label="Downloads"
              onClick={() => {
                setSearch('');
                setActiveTab('downloads');
              }}
            />
          </div>
        )}
      </header>

      <div
        className={`max-w-[1060px] mx-auto ${
          mobile ? 'px-3.5 pt-4 pb-10 flex flex-col gap-5' : 'flex px-5 pt-6 pb-16 gap-9'
        }`}
      >
        {/* Desktop Sidebar Navigation */}
        {!mobile && (
          <aside className="w-[220px] shrink-0 sticky top-20 self-start flex flex-col gap-1 select-none">
            <NavBtn
              active={activeTab === 'started'}
              icon={<UserIcon className="w-4 h-4" />}
              label="Get started"
              onClick={() => {
                setSearch('');
                setActiveTab('started');
              }}
            />
            <NavBtn
              active={activeTab === 'appearance'}
              icon={<ContrastIcon className="w-4 h-4" />}
              label="Appearance"
              onClick={() => {
                setSearch('');
                setActiveTab('appearance');
              }}
            />
            <NavBtn
              active={activeTab === 'tabs'}
              icon={<WindowCardIcon className="w-4 h-4" />}
              label="Tabs"
              onClick={() => {
                setSearch('');
                setActiveTab('tabs');
              }}
            />
            <NavBtn
              active={activeTab === 'privacy'}
              icon={<ShieldIcon className="w-4 h-4" />}
              label="Shields & Privacy"
              onClick={() => {
                setSearch('');
                setActiveTab('privacy');
              }}
            />
            <div className="h-px bg-[#22252e] my-2 mx-1.5" />
            <NavBtn
              active={activeTab === 'history'}
              icon={<ClockIcon className="w-4 h-4" />}
              label="History"
              onClick={() => {
                setSearch('');
                setActiveTab('history');
              }}
            />
            <NavBtn
              active={activeTab === 'bookmarks'}
              icon={<BookmarkIcon className="w-4 h-4" />}
              label="Bookmarks"
              onClick={() => {
                setSearch('');
                setActiveTab('bookmarks');
              }}
            />
            <NavBtn
              active={activeTab === 'downloads'}
              icon={<DownloadIcon className="w-4 h-4" />}
              label="Downloads"
              onClick={() => {
                setSearch('');
                setActiveTab('downloads');
              }}
            />
          </aside>
        )}

        <main className={`flex-1 ${mobile ? 'w-full' : 'max-w-[680px]'} flex flex-col gap-6`}>
          {showSec('started') && (
            <section className="flex flex-col gap-3">
              <SectionTitle>Get started</SectionTitle>
              <Card>
                {matchesQuery('Profile name local device') && (
                  <Row
                    label="Profile name"
                    sub="Local profile stored strictly on your device (no cloud account bloat)"
                  >
                    <input
                      value={cfg.profile_name}
                      onChange={(e) => setCfg({ ...cfg, profile_name: e.target.value })}
                      onBlur={() => void updateCfg({ profile_name: cfg.profile_name })}
                      placeholder="Profile name"
                      className="h-9 w-[170px] sm:w-[215px] rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                    />
                  </Row>
                )}

                {matchesQuery('Default browser make nuvora main') && (
                  <Row
                    label="Default browser"
                    sub={
                      mobile
                        ? 'Use Android Default Apps role prompt to make Nuvora your default web browser'
                        : 'Register Nuvora and open Windows Default Apps to make Nuvora your main browser'
                    }
                  >
                    <button
                      type="button"
                      onClick={async () => {
                        const r = await nuvoraApi.requestDefaultBrowser();
                        showToast(
                          r.ok
                            ? mobile
                              ? 'Choose Nuvora in the Android Default Browser prompt'
                              : 'Opened Windows Default Apps — select Nuvora'
                            : 'Could not open Default Browser settings'
                        );
                      }}
                      className="h-[34px] px-4 rounded-full bg-[#a5b4fc] hover:bg-[#b8c4fd] text-[#12141b] font-semibold text-[12.5px] transition-colors shrink-0"
                    >
                      Set as default
                    </button>
                  </Row>
                )}

                {matchesQuery('Import bookmarks and settings history chrome edge brave html') && (
                  <Row
                    label="Import bookmarks"
                    sub={
                      mobile
                        ? 'Import saved bookmarks from a standard bookmarks.html file'
                        : 'Import bookmarks & history from Chrome, Edge, Brave, or an HTML file'
                    }
                  >
                    <button
                      type="button"
                      onClick={() => setImportModalOpen(true)}
                      className="h-[34px] px-4 rounded-full border border-[#363a47] bg-[#1e2029] hover:bg-[#272a35] text-[#e4e6eb] text-[12.5px] font-medium transition-colors shrink-0"
                    >
                      Import data...
                    </button>
                  </Row>
                )}

                {matchesQuery('On startup new tab continue specific pages') && (
                  <div className="flex flex-col gap-3 px-4 py-3.5 border-b border-[#22252f] last:border-b-0">
                    <div className="text-[13.5px] text-[#e6e8ed]">On startup</div>
                    <div className="flex flex-col gap-2.5 pl-1">
                      {(
                        [
                          ['newtab', 'Open the new tab page'],
                          ['continue', 'Continue where you left off'],
                          ['custom', 'Open a specific page or set of pages'],
                        ] as const
                      ).map(([val, lbl]) => (
                        <label
                          key={val}
                          className="flex items-center gap-3 cursor-pointer text-[13px] text-[#dcdfe6]"
                        >
                          <input
                            type="radio"
                            name="startup_mode"
                            checked={cfg.startup_mode === val}
                            onChange={() => void updateCfg({ startup_mode: val })}
                            className="accent-[#a5b4fc] w-4 h-4 cursor-pointer"
                          />
                          <span>{lbl}</span>
                        </label>
                      ))}
                    </div>
                    {cfg.startup_mode === 'custom' && (
                      <div className="pl-7">
                        <input
                          value={cfg.startup_urls}
                          onChange={(e) => setCfg({ ...cfg, startup_urls: e.target.value })}
                          onBlur={() => void updateCfg({ startup_urls: cfg.startup_urls })}
                          placeholder="https://www.google.com, https://github.com"
                          className="h-9 w-full rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                        />
                      </div>
                    )}
                  </div>
                )}
              </Card>

              <SectionTitle className="mt-2">New Tab Page &amp; Search</SectionTitle>
              <Card>
                {matchesQuery('New tab page shows dashboard blank') && (
                  <Row label="New tab page shows">
                    <Select
                      value={cfg.newtab_shows}
                      onChange={(v) =>
                        void updateCfg({ newtab_shows: v as AppSettings['newtab_shows'] })
                      }
                      options={[
                        ['dashboard', 'Dashboard'],
                        ['blank', 'Blank page'],
                      ]}
                    />
                  </Row>
                )}
                {matchesQuery('Customize new tab page wallpapers shortcuts') && (
                  <Row
                    label="Customize new tab page"
                    sub="Choose built-in photography wallpapers, upload custom image, or edit shortcuts"
                  >
                    <a
                      href="http://brows.internal/newtab"
                      onClick={(e) => openTargetUrl(e, 'http://brows.internal/newtab')}
                      className="h-[34px] px-4 rounded-full border border-[#363a47] bg-[#1e2029] hover:bg-[#272a35] text-[#e4e6eb] text-[12.5px] font-medium inline-flex items-center no-underline transition-colors shrink-0"
                    >
                      Open New Tab
                    </a>
                  </Row>
                )}
                {matchesQuery('Search engine address bar google duckduckgo brave bing') && (
                  <Row
                    label="Search engine"
                    sub="Applies to the address bar omnibox and New Tab search"
                  >
                    <Select
                      value={cfg.search_engine}
                      onChange={(v) =>
                        void updateCfg({ search_engine: v as AppSettings['search_engine'] })
                      }
                      options={[
                        ['google', 'Google'],
                        ['duckduckgo', 'DuckDuckGo'],
                        ['brave', 'Brave Search'],
                        ['bing', 'Bing'],
                      ]}
                    />
                  </Row>
                )}
              </Card>

              {versionInfo && (
                <Card>
                  <div className="flex flex-col gap-2.5 px-4 py-3.5">
                    <div className="flex items-center justify-between gap-3 flex-wrap">
                      <div>
                        <div className="text-[13px] font-medium text-[#e6e8ed]">
                          Nuvora v{versionInfo.versionName} ({versionInfo.platform === 'android' ? 'Android Mobile' : 'Windows Desktop'})
                        </div>
                        <div className="text-[11.5px] text-[#7f8594] mt-0.5">
                          {updateState
                            ? updateState.ok
                              ? updateState.available
                                ? `Update available: ${updateState.tag || `v${updateState.latest_version}`}`
                                : 'You are up to date.'
                              : updateState.error || 'Could not check for updates.'
                            : 'Check for official in-place updates without losing data.'}
                        </div>
                      </div>
                      <div className="flex items-center gap-2">
                        {updateState?.available && updateState.asset_url && (
                          <button
                            type="button"
                            disabled={installingUpdate}
                            onClick={async () => {
                              setInstallingUpdate(true);
                              try {
                                const res = await nuvoraApi.installUpdate(
                                  updateState.asset_url!,
                                  updateState.asset_name || ''
                                );
                                showToast(
                                  res.ok
                                    ? isAndroid()
                                      ? 'Downloading update APK — open Downloads when finished to install'
                                      : 'Update downloaded — launching in-place installer'
                                    : res.error || 'Could not start update'
                                );
                              } finally {
                                setInstallingUpdate(false);
                              }
                            }}
                            className="h-8 px-3.5 rounded-full bg-[#a5b4fc] text-[#111318] font-semibold text-[12px] disabled:opacity-50"
                          >
                            {installingUpdate ? 'Downloading…' : 'Update now'}
                          </button>
                        )}
                        <button
                          type="button"
                          disabled={checkingUpdate}
                          onClick={async () => {
                            setCheckingUpdate(true);
                            try {
                              const res = await nuvoraApi.checkForUpdates();
                              setUpdateState(res);
                              if (!res.ok) {
                                showToast(res.error || 'Could not check for updates');
                              } else if (res.available) {
                                showToast(`Update available: ${res.tag || res.latest_version}`);
                              } else {
                                showToast('Nuvora is up to date');
                              }
                            } catch {
                              showToast('Could not reach update server');
                            } finally {
                              setCheckingUpdate(false);
                            }
                          }}
                          className="h-8 px-3 rounded-full border border-[#343846] text-[#c9cdd8] text-[12px] hover:bg-white/5 disabled:opacity-50 transition-colors"
                        >
                          {checkingUpdate ? 'Checking…' : 'Check for updates'}
                        </button>
                      </div>
                    </div>
                  </div>
                </Card>
              )}
            </section>
          )}

          {showSec('appearance') && (
            <section className="flex flex-col gap-3">
              <SectionTitle>Appearance</SectionTitle>
              <Card>
                {matchesQuery('Theme dark midnight light') && (
                  <Row label="Theme">
                    <Select
                      value={cfg.theme}
                      onChange={(v) => void updateCfg({ theme: v as AppSettings['theme'] })}
                      options={[
                        ['dark', 'Dark'],
                        ['midnight', 'Midnight OLED'],
                        ['light', 'Light'],
                      ]}
                    />
                  </Row>
                )}
                {!mobile && matchesQuery('Bookmarks bar always never new tab') && (
                  <Row label="Bookmarks bar">
                    <Select
                      value={cfg.bookmarks_bar}
                      onChange={(v) =>
                        void updateCfg({ bookmarks_bar: v as AppSettings['bookmarks_bar'] })
                      }
                      options={[
                        ['newtab', 'Only show on New Tab page'],
                        ['always', 'Always'],
                        ['never', 'Never'],
                      ]}
                    />
                  </Row>
                )}
                {!mobile && matchesQuery('Show tab search button') && (
                  <Row label="Show tab search button">
                    <Toggle
                      checked={cfg.show_tab_search}
                      onChange={(v) => void updateCfg({ show_tab_search: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Show home button') && (
                  <Row
                    label="Show home button"
                    sub={cfg.show_home_button ? 'Enabled in navigation bar' : 'Disabled'}
                  >
                    <Toggle
                      checked={cfg.show_home_button}
                      onChange={(v) => void updateCfg({ show_home_button: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Show autocomplete suggestions address bar history bookmarks') && (
                  <div className="flex flex-col gap-3 px-4 py-3.5 border-b border-[#22252f] last:border-b-0">
                    <div className="flex items-center justify-between gap-3">
                      <span className="text-[13.5px] text-[#e6e8ed]">
                        Show autocomplete suggestions in address bar
                      </span>
                      <Toggle
                        checked={cfg.autocomplete}
                        onChange={(v) => void updateCfg({ autocomplete: v })}
                      />
                    </div>
                    <div
                      className={`flex flex-col gap-2.5 pl-5 transition-opacity ${
                        cfg.autocomplete ? 'opacity-100' : 'opacity-45 pointer-events-none'
                      }`}
                    >
                      {(
                        [
                          ['ac_history', 'Browsing History'],
                          ['ac_bookmarks', 'Bookmarks'],
                          ['ac_quick_cmds', 'Quick Actions & Popular Sites'],
                        ] as const
                      ).map(([k, lbl]) => (
                        <label
                          key={k}
                          className="flex items-center gap-3 cursor-pointer text-[13px] text-[#dcdfe6]"
                        >
                          <input
                            type="checkbox"
                            checked={cfg[k]}
                            onChange={(e) => void updateCfg({ [k]: e.target.checked })}
                            className="accent-[#a5b4fc] w-4 h-4 cursor-pointer"
                          />
                          <span>{lbl}</span>
                        </label>
                      ))}
                    </div>
                  </div>
                )}
              </Card>
            </section>
          )}

          {showSec('tabs') && (
            <section className="flex flex-col gap-3">
              <SectionTitle>Tabs</SectionTitle>
              <Card>
                {matchesQuery('Use vertical tabs sidebar') && (
                  <Row label="Use vertical tabs" sub="Move the tab strip to a clean left sidebar">
                    <Toggle
                      checked={cfg.vertical_tabs}
                      onChange={(v) => void updateCfg({ vertical_tabs: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Always hide tab close button') && (
                  <Row label="Always hide tab close button">
                    <Toggle
                      checked={cfg.hide_tab_close}
                      onChange={(v) => void updateCfg({ hide_tab_close: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Allow middle button click to close tabs') && (
                  <Row label="Allow middle button click to close tabs">
                    <Toggle
                      checked={cfg.middle_click_close}
                      onChange={(v) => void updateCfg({ middle_click_close: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Use scrollable tab strip') && (
                  <Row label="Use scrollable tab strip">
                    <Toggle
                      checked={cfg.scrollable_tabs}
                      onChange={(v) => void updateCfg({ scrollable_tabs: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Tab hover mode card none') && (
                  <Row label="Tab hover mode">
                    <Select
                      value={cfg.tab_hover_mode}
                      onChange={(v) =>
                        void updateCfg({ tab_hover_mode: v as AppSettings['tab_hover_mode'] })
                      }
                      options={[
                        ['card', 'Card'],
                        ['none', 'None'],
                      ]}
                    />
                  </Row>
                )}
                {matchesQuery('Inactive tabs appearance dotted circle') && (
                  <Row
                    label="Inactive tabs appearance"
                    sub="A dotted circle appears around inactive site icons"
                  >
                    <Toggle
                      checked={cfg.inactive_tabs_dim}
                      onChange={(v) => void updateCfg({ inactive_tabs_dim: v })}
                    />
                  </Row>
                )}
              </Card>
            </section>
          )}

          {showSec('privacy') && (
            <section className="flex flex-col gap-3">
              <SectionTitle>Shields &amp; Privacy</SectionTitle>
              <Card>
                {matchesQuery('Block trackers and ads adblock chromium') && (
                  <Row
                    label="Trackers & ads blocking (Nuvora Shields)"
                    sub="Intercepts ad/tracker network requests and hides cosmetic ad elements"
                  >
                    <Toggle
                      checked={cfg.adblock_enabled}
                      onChange={(v) => void updateCfg({ adblock_enabled: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Upgrade connections to HTTPS') && (
                  <Row
                    label="Upgrade connections to HTTPS"
                    sub="Automatically upgrade non-local http:// links to secure https://"
                  >
                    <Toggle
                      checked={cfg.https_upgrade}
                      onChange={(v) => void updateCfg({ https_upgrade: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Strip tracking parameters from URLs utm fbclid gclid') && (
                  <Row
                    label="Strip tracking parameters from URLs"
                    sub="Removes utm_*, fbclid, gclid, msclkid and 20+ click trackers before loading"
                  >
                    <Toggle
                      checked={cfg.strip_tracking}
                      onChange={(v) => void updateCfg({ strip_tracking: v })}
                    />
                  </Row>
                )}
                {mobile && matchesQuery('Allow website cookies') && (
                  <Row
                    label="Allow website cookies"
                    sub="Required by most sign-in sessions; disable to block all site cookies"
                  >
                    <Toggle
                      checked={cfg.cookies_enabled !== false}
                      onChange={(v) => void updateCfg({ cookies_enabled: v })}
                    />
                  </Row>
                )}
                {mobile && matchesQuery('Block third-party cookies in private tabs') && (
                  <Row
                    label="Block third-party cookies in Private tabs"
                    sub="Prevents cross-site cookie tracking inside private tabs"
                  >
                    <Toggle
                      checked={cfg.third_party_cookies_blocked_in_private !== false}
                      onChange={(v) =>
                        void updateCfg({ third_party_cookies_blocked_in_private: v })
                      }
                    />
                  </Row>
                )}
                {matchesQuery('Clear browsing history on exit') && (
                  <Row
                    label="Clear browsing history on exit"
                    sub="Automatically wipe visited history when closing Nuvora"
                  >
                    <Toggle
                      checked={cfg.clear_on_exit}
                      onChange={(v) => void updateCfg({ clear_on_exit: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Delete browsing data clear history cookies cache') && (
                  <Row
                    label="Clear browsing data"
                    sub={
                      mobile
                        ? 'Wipe browsing history, cookies, WebStorage, and cached files immediately'
                        : 'Immediately clear all stored browsing history from SQLite'
                    }
                  >
                    <button
                      type="button"
                      onClick={() => void (mobile ? clearAllBrowsingData() : clearAllHistory())}
                      className="h-[34px] px-4 rounded-full border border-[#5b2630] bg-[#1e2029] hover:bg-rose-500/15 text-rose-300 text-[12.5px] font-medium transition-colors shrink-0"
                    >
                      {mobile ? 'Clear all data' : 'Clear browsing history'}
                    </button>
                  </Row>
                )}
              </Card>

              {mobile && (
                <div className="rounded-xl bg-[#14161f] border border-[#252836] p-3.5 text-[12px] text-[#949ba9] leading-relaxed">
                  <strong className="text-[#d6dae4]">Private Browsing Storage Note:</strong> Private tabs never record URLs to Nuvora SQLite history or session storage, disable WebView disk cache and remote search suggestions, block third-party cookies by default, and purge session cookies when all private tabs close. Because Android System WebView shares a single process-wide <code className="text-[#a5b4fc]">CookieManager</code> across views on older Android versions, persistent first-party cookies set by a site may remain until you tap <em>Clear all data</em>.
                </div>
              )}
            </section>
          )}

          {showSec('pulse') && (
            <section className="flex flex-col gap-3">
              <SectionTitle>Nuvora Pulse</SectionTitle>
              {!pulse ? (
                <Card>
                  <div className="p-5 text-center text-[#7f8594] text-[12.5px]">
                    Loading Nuvora Pulse settings...
                  </div>
                </Card>
              ) : (
                <>
                  <Card>
                    {matchesQuery('Nuvora Pulse notifications enable master') && (
                      <Row
                        label="Nuvora Pulse notifications"
                        sub="Optional periodic notifications for Nuvora news, releases, tips and announcements"
                      >
                        <Toggle
                          checked={pulse.enabled}
                          onChange={(v) => void updatePulse({ enabled: v })}
                        />
                      </Row>
                    )}
                    {matchesQuery('Notification permission status Android') && (
                      <Row
                        label="Notification permission"
                        sub={pulsePermissionText(pulse.permission)}
                      >
                        <div className="flex items-center gap-2 shrink-0">
                          <span
                            className={`text-[11px] font-medium px-2 py-1 rounded-full ${
                              pulse.permission === 'granted'
                                ? 'bg-emerald-400/15 text-emerald-300'
                                : 'bg-amber-400/15 text-amber-200'
                            }`}
                          >
                            {pulse.permission === 'granted'
                              ? 'Allowed'
                              : pulse.permission === 'not_requested'
                              ? 'Not requested'
                              : pulse.permission === 'denied'
                              ? 'Denied'
                              : 'Blocked'}
                          </span>
                          {pulse.permission !== 'granted' && (
                            <button
                              type="button"
                              onClick={() => void nuvoraApi.openPulseNotificationSettings()}
                              className="h-8 px-3 rounded-full border border-[#363a47] bg-[#1e2029] hover:bg-[#272a35] text-[#e4e6eb] text-[11.5px] font-medium transition-colors"
                            >
                              System settings
                            </button>
                          )}
                        </div>
                      </Row>
                    )}
                    {matchesQuery('Test notification send permission channel') && (
                      <Row
                        label="Test notification"
                        sub="Post a test notification to verify permission and channel settings"
                      >
                        <button
                          type="button"
                          onClick={() => void sendPulseTest()}
                          className="h-[32px] px-3.5 rounded-full border border-[#363a47] bg-[#1e2029] hover:bg-[#272a35] text-[#e4e6eb] text-[12px] font-medium transition-colors shrink-0"
                        >
                          Send test
                        </button>
                      </Row>
                    )}
                  </Card>

                  <SectionTitle className="mt-2">Categories</SectionTitle>
                  <Card>
                    {(
                      [
                        [
                          'news_enabled',
                          'Nuvora News',
                          'Project news and stories from the Nuvora team',
                          'Nuvora News category',
                        ],
                        [
                          'updates_enabled',
                          'Nuvora Updates',
                          'New browser releases, features and improvements',
                          'Nuvora Updates releases new versions',
                        ],
                        [
                          'tips_enabled',
                          'Nuvora Tips',
                          'Useful browsing tips for getting more out of Nuvora',
                          'Nuvora Tips browsing tips',
                        ],
                        [
                          'announcements_enabled',
                          'Nuvora Announcements',
                          'Developer announcements and important notices',
                          'Nuvora Announcements developer',
                        ],
                      ] as const
                    ).map(([key, label, sub, searchText]) =>
                      matchesQuery(searchText) ? (
                        <Row key={key} label={label} sub={sub}>
                          <Toggle
                            checked={pulse[key]}
                            onChange={(v) => void updatePulse({ [key]: v })}
                          />
                        </Row>
                      ) : null
                    )}
                  </Card>

                  <SectionTitle className="mt-2">Schedule</SectionTitle>
                  <Card>
                    {matchesQuery('Frequency interval hours 1 3 6 12 24 disabled') && (
                      <Row
                        label="Sync frequency"
                        sub="Approximate background check interval. Delivery times are not exact."
                      >
                        <Select
                          value={String(pulse.frequency_hours)}
                          onChange={(v) => void updatePulse({ frequency_hours: Number(v) })}
                          options={[
                            ['0', 'Disabled'],
                            ['1', 'Every 1 hour'],
                            ['3', 'Every 3 hours'],
                            ['6', 'Every 6 hours'],
                            ['12', 'Every 12 hours'],
                            ['24', 'Every 24 hours'],
                          ]}
                        />
                      </Row>
                    )}
                    {matchesQuery('Daily notification limit maximum per day') && (
                      <Row
                        label="Daily notification limit"
                        sub="Maximum Pulse notifications delivered per day"
                      >
                        <Select
                          value={String(pulse.daily_limit)}
                          onChange={(v) => void updatePulse({ daily_limit: Number(v) })}
                          options={[
                            ['1', '1 per day'],
                            ['2', '2 per day'],
                            ['3', '3 per day'],
                            ['5', '5 per day'],
                            ['10', '10 per day'],
                          ]}
                        />
                      </Row>
                    )}
                    {matchesQuery('Quiet hours start end do not disturb') && (
                      <Row
                        label="Quiet hours"
                        sub="Hold notifications during this time window"
                      >
                        <Toggle
                          checked={pulse.quiet_hours_enabled}
                          onChange={(v) => void updatePulse({ quiet_hours_enabled: v })}
                        />
                      </Row>
                    )}
                    {pulse.quiet_hours_enabled &&
                      matchesQuery('Quiet hours start time') && (
                        <>
                          <Row label="Quiet start">
                            <input
                              type="time"
                              value={minutesToTimeValue(pulse.quiet_start_minutes)}
                              onChange={(e) =>
                                void updatePulse({
                                  quiet_start_minutes: timeValueToMinutes(e.target.value),
                                })
                              }
                              className="h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                            />
                          </Row>
                          <Row label="Quiet end">
                            <input
                              type="time"
                              value={minutesToTimeValue(pulse.quiet_end_minutes)}
                              onChange={(e) =>
                                void updatePulse({
                                  quiet_end_minutes: timeValueToMinutes(e.target.value),
                                })
                              }
                              className="h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                            />
                          </Row>
                        </>
                      )}
                  </Card>

                  <div className="rounded-xl bg-[#14161f] border border-[#252836] p-3.5 text-[12px] text-[#949ba9] leading-relaxed">
                    Nuvora Pulse uses periodic Android WorkManager sync over HTTPS to check the
                    Nuvora content feed and GitHub Releases. It never reads your browsing history or
                    visited URLs. Update notifications appear only when a newer Nuvora version is
                    available.
                  </div>
                </>
              )}
            </section>
          )}

          {!q && activeTab === 'history' && (
            <section className="flex flex-col gap-3">
              <div className="flex flex-wrap justify-between items-center gap-2.5">
                <SectionTitle>Browsing History</SectionTitle>
                <button
                  type="button"
                  onClick={() => void clearAllHistory()}
                  className="h-[34px] px-4 rounded-full border border-[#5b2630] bg-[#1e2029] hover:bg-rose-500/15 text-rose-300 text-[12.5px] font-medium transition-colors"
                >
                  Clear all history
                </button>
              </div>

              {/* Search History Input */}
              <div className="h-10 rounded-xl bg-[#16181e] border border-[#2a2d38] focus-within:border-[#a5b4fc] px-3.5 flex items-center gap-2.5">
                <SearchIcon className="w-4 h-4 text-[#8b919e] shrink-0" />
                <input
                  value={historySearch}
                  onChange={(e) => setHistorySearch(e.target.value)}
                  placeholder="Search visited pages..."
                  className="flex-1 bg-transparent border-0 outline-none text-[13px] text-[#e6e8ed]"
                />
                {historySearch && (
                  <button
                    type="button"
                    onClick={() => setHistorySearch('')}
                    className="text-[#8b919e] hover:text-white"
                  >
                    <CloseIcon className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>

              <Card>
                {history.length === 0 ? (
                  <div className="p-7 text-center text-[#7f8594] text-[13px]">
                    {historySearch ? 'No matching history entries found' : 'No browsing history recorded'}
                  </div>
                ) : (
                  history.map((h) => {
                    const fav = getFaviconUrl(h.url);
                    const dt = new Date((h.visited_at || 0) * 1000);
                    const timeStr = isNaN(dt.getTime())
                      ? ''
                      : dt.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
                    return (
                      <div
                        key={h.id}
                        className="flex items-center gap-3 px-4 py-2.5 border-b border-[#22252f] last:border-b-0"
                      >
                        {fav && <img src={fav} alt="" className="w-4 h-4 rounded-[3px] shrink-0" />}
                        <div className="flex-1 min-w-0">
                          <a
                            href={h.url}
                            onClick={(e) => openTargetUrl(e, h.url)}
                            className="block text-[13px] text-[#e6e8ed] hover:text-[#a5b4fc] truncate no-underline"
                          >
                            {h.title || h.url}
                          </a>
                          <div className="text-[11.5px] text-[#7f8594] truncate">{h.url}</div>
                        </div>
                        <span className="text-[11.5px] text-[#7f8594] shrink-0">{timeStr}</span>
                        <button
                          type="button"
                          title="Remove from history"
                          onClick={async () => {
                            await nuvoraApi.deleteHistoryItem(h.id);
                            void loadHistory(historySearch);
                          }}
                          className="w-8 h-8 rounded-lg hover:bg-white/10 text-[#8c92a0] hover:text-white grid place-items-center shrink-0"
                        >
                          <CloseIcon className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    );
                  })
                )}
              </Card>
            </section>
          )}

          {!q && activeTab === 'bookmarks' && (
            <section className="flex flex-col gap-3">
              <SectionTitle>Bookmarks</SectionTitle>
              <Card>
                <form
                  onSubmit={handleAddBookmark}
                  className="flex flex-col sm:flex-row items-stretch sm:items-center gap-2.5 px-4 py-3"
                >
                  <input
                    value={bmTitle}
                    onChange={(e) => setBmTitle(e.target.value)}
                    placeholder="Title (e.g. Rust Docs)"
                    required
                    className="flex-1 h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                  />
                  <input
                    value={bmUrl}
                    onChange={(e) => setBmUrl(e.target.value)}
                    placeholder="https://doc.rust-lang.org"
                    required
                    className="flex-[1.4] h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                  />
                  <button
                    type="submit"
                    className="h-9 px-4 rounded-full bg-[#a5b4fc] hover:bg-[#b8c4fd] text-[#12141b] font-semibold text-[12.5px] transition-colors shrink-0"
                  >
                    Add
                  </button>
                </form>
              </Card>

              <Card>
                {bookmarks.length === 0 ? (
                  <div className="p-7 text-center text-[#7f8594] text-[13px]">
                    No bookmarks saved yet
                  </div>
                ) : (
                  bookmarks.map((b) => {
                    const fav = getFaviconUrl(b.url);
                    const isEditing = editingBmId === b.id;

                    if (isEditing) {
                      return (
                        <form
                          key={b.id}
                          onSubmit={handleSaveEditBookmark}
                          className="flex flex-col gap-2 px-4 py-3 border-b border-[#22252f] last:border-b-0 bg-[#1a1d26]"
                        >
                          <div className="flex flex-col sm:flex-row gap-2">
                            <input
                              value={editBmTitle}
                              onChange={(e) => setEditBmTitle(e.target.value)}
                              placeholder="Bookmark title"
                              required
                              className="flex-1 h-9 rounded-lg border border-[#343846] bg-[#12141a] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                            />
                            <input
                              value={editBmUrl}
                              onChange={(e) => setEditBmUrl(e.target.value)}
                              placeholder="https://..."
                              required
                              className="flex-[1.4] h-9 rounded-lg border border-[#343846] bg-[#12141a] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                            />
                          </div>
                          <div className="flex justify-end gap-2">
                            <button
                              type="button"
                              onClick={() => setEditingBmId(null)}
                              className="h-8 px-3.5 rounded-lg border border-white/15 text-[12px] text-[#c7cbd4]"
                            >
                              Cancel
                            </button>
                            <button
                              type="submit"
                              className="h-8 px-3.5 rounded-lg bg-[#a5b4fc] text-[#111318] font-semibold text-[12px]"
                            >
                              Save
                            </button>
                          </div>
                        </form>
                      );
                    }

                    return (
                      <div
                        key={b.id}
                        className="flex items-center gap-3 px-4 py-2.5 border-b border-[#22252f] last:border-b-0"
                      >
                        {fav && <img src={fav} alt="" className="w-4 h-4 rounded-[3px] shrink-0" />}
                        <div className="flex-1 min-w-0">
                          <a
                            href={b.url}
                            onClick={(e) => openTargetUrl(e, b.url)}
                            className="block text-[13px] text-[#e6e8ed] hover:text-[#a5b4fc] truncate no-underline"
                          >
                            {b.title || b.url}
                          </a>
                          <div className="text-[11.5px] text-[#7f8594] truncate">{b.url}</div>
                        </div>
                        <button
                          type="button"
                          title="Edit bookmark"
                          onClick={() => startEditBookmark(b)}
                          className="w-8 h-8 rounded-lg hover:bg-white/10 text-[#8c92a0] hover:text-white grid place-items-center shrink-0"
                        >
                          <EditIcon className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          title="Delete bookmark"
                          onClick={async () => {
                            await nuvoraApi.deleteBookmark(b.id);
                            void loadBookmarks();
                          }}
                          className="w-8 h-8 rounded-lg hover:bg-white/10 text-[#8c92a0] hover:text-white grid place-items-center shrink-0"
                        >
                          <CloseIcon className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    );
                  })
                )}
              </Card>
            </section>
          )}

          {!q && activeTab === 'downloads' && (
            <section className="flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <SectionTitle>Downloads</SectionTitle>
                <div className="flex items-center gap-2 text-[12px] text-[#8c92a0] flex-wrap">
                  {!mobile && (
                    <button
                      type="button"
                      onClick={async () => {
                        const res = await nuvoraApi.openDownloadsFolder();
                        if (!res.ok) showToast(res.error || 'Could not open folder');
                      }}
                      className="px-2 py-1 rounded-md hover:text-[#e6e8ed] hover:bg-white/5 transition-colors"
                    >
                      Open folder
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => void loadDownloads()}
                    className="px-2 py-1 rounded-md hover:text-[#e6e8ed] hover:bg-white/5 transition-colors"
                  >
                    Refresh
                  </button>
                  {downloads.length > 0 && (
                    <button
                      type="button"
                      onClick={async () => {
                        await nuvoraApi.clearDownloads();
                        void loadDownloads();
                        showToast('Download history cleared (files kept)');
                      }}
                      className="px-2 py-1 rounded-md hover:text-[#e6e8ed] hover:bg-white/5 transition-colors"
                    >
                      Clear all history
                    </button>
                  )}
                </div>
              </div>

              {mobile && (
                <Card>
                  <form
                    onSubmit={handleManualDownload}
                    className="flex items-center gap-2 px-3.5 py-3"
                  >
                    <DownloadIcon className="w-4 h-4 text-[#8c92a0] shrink-0" />
                    <input
                      value={manualDownloadUrl}
                      onChange={(e) => setManualDownloadUrl(e.target.value)}
                      placeholder="Direct file URL (https://...)"
                      required
                      className="flex-1 h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[12.5px] outline-none focus:border-[#a5b4fc] min-w-0"
                    />
                    <button
                      type="submit"
                      className="h-9 px-3.5 rounded-full bg-[#a5b4fc] text-[#111318] font-semibold text-[12px] shrink-0"
                    >
                      Download
                    </button>
                  </form>
                </Card>
              )}

              {!mobile && (
                <Card>
                  <form
                    onSubmit={saveDownloadLocation}
                    className="flex flex-col gap-2 px-3.5 py-3"
                  >
                    <div className="text-[12px] text-[#8c92a0]">
                      Download location:{' '}
                      <span className="text-[#c9cdd8] break-all">
                        {downloadLocation?.path || 'System Downloads folder'}
                      </span>
                    </div>
                    <div className="flex items-center gap-2">
                      <input
                        value={downloadDirInput}
                        onChange={(e) => setDownloadDirInput(e.target.value)}
                        placeholder={downloadLocation?.default_path || 'Default Downloads folder'}
                        aria-label="Custom download folder"
                        className="flex-1 h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[12.5px] outline-none focus:border-[#a5b4fc] min-w-0"
                      />
                      <button
                        type="submit"
                        className="h-9 px-3 rounded-full bg-[#a5b4fc] text-[#111318] font-semibold text-[12px] shrink-0"
                      >
                        Save folder
                      </button>
                      {downloadLocation && !downloadLocation.using_default && (
                        <button
                          type="button"
                          onClick={async () => {
                            const res = await nuvoraApi.setDownloadsLocation('');
                            if (res.ok) {
                              setDownloadLocation(res);
                              setDownloadDirInput('');
                              showToast('Using system Downloads folder');
                            }
                          }}
                          className="h-9 px-3 rounded-full border border-[#343846] text-[#c9cdd8] text-[12px] shrink-0 hover:bg-white/5 transition-colors"
                        >
                          Use default
                        </button>
                      )}
                    </div>
                  </form>
                </Card>
              )}

              {downloads.length > 0 && (
                <div className="relative">
                  <SearchIcon className="w-4 h-4 text-[#7f8594] absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
                  <input
                    value={downloadSearch}
                    onChange={(e) => setDownloadSearch(e.target.value)}
                    placeholder="Search downloads by filename, source, or URL"
                    aria-label="Search downloads"
                    className="w-full h-9 rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] pl-9 pr-3 text-[12.5px] outline-none focus:border-[#a5b4fc]"
                  />
                </div>
              )}

              <Card>
                {downloads.length === 0 ? (
                  <div className="p-7 text-center text-[#7f8594] text-[13px]">
                    No downloads yet.
                  </div>
                ) : (() => {
                  const dq = downloadSearch.trim().toLowerCase();
                  const filtered = downloads.filter((dl) => {
                    if (!dq) return true;
                    const haystack = [
                      dl.file_name,
                      dl.url,
                      downloadSourceLabel(dl.url),
                      dl.status,
                      dl.mime_type,
                      dl.error || '',
                    ]
                      .join(' ')
                      .toLowerCase();
                    return haystack.includes(dq);
                  });
                  if (filtered.length === 0) {
                    return (
                      <div className="p-7 text-center text-[#7f8594] text-[13px]">
                        No downloads match your search.
                      </div>
                    );
                  }
                  const groups: { label: string; items: DownloadItem[] }[] = [];
                  for (const dl of filtered) {
                    const label = downloadDayLabel(dl.created_at);
                    const last = groups[groups.length - 1];
                    if (last && last.label === label) last.items.push(dl);
                    else groups.push({ label, items: [dl] });
                  }
                  return groups.map((group) => (
                    <div key={group.label}>
                      <div className="px-4 py-2 text-[11px] font-semibold uppercase tracking-wide text-[#7f8594] bg-white/[0.02] border-b border-[#22252f]">
                        {group.label}
                      </div>
                      {group.items.map((dl) => {
                        const running = dl.status === 'running' || dl.status === 'pending';
                        const bytes =
                          typeof dl.bytes_downloaded === 'number' && dl.bytes_downloaded > 0
                            ? dl.bytes_downloaded
                            : dl.status === 'completed'
                            ? dl.bytes_total
                            : 0;
                        const sizeText =
                          running && dl.bytes_total > 0
                            ? `${formatDownloadBytes(bytes)} / ${formatDownloadBytes(dl.bytes_total)}`
                            : dl.bytes_total > 0
                            ? formatDownloadBytes(dl.bytes_total)
                            : bytes > 0
                            ? formatDownloadBytes(bytes)
                            : '';
                        const pct =
                          dl.bytes_total > 0
                            ? Math.min(100, Math.round(((bytes || 0) / dl.bytes_total) * 100))
                            : null;
                        const statusText = downloadStatusText(dl, running ? pct : null);
                        const source = downloadSourceLabel(dl.url);
                        const isMissing =
                          dl.status === 'missing' || (dl.status === 'completed' && dl.file_exists === false);
                        const statusColor =
                          dl.status === 'completed' && !isMissing
                            ? 'text-emerald-300/90'
                            : dl.status === 'failed' || isMissing
                            ? 'text-[#d69a9a]'
                            : dl.status === 'cancelled' || dl.status === 'interrupted'
                            ? 'text-[#d6b08a]'
                            : 'text-[#a5b4fc]';
                        const actionBtn =
                          'px-2 py-1 rounded-md text-[11.5px] text-[#a7adbc] hover:text-[#e6e8ed] hover:bg-white/5 transition-colors disabled:opacity-40 disabled:pointer-events-none';
                        const showActions = true;
                        const fileTypeLabel = dl.mime_type && dl.mime_type !== 'application/octet-stream'
                          ? dl.mime_type.split('/').pop()?.toUpperCase() || dl.mime_type
                          : '';

                        return (
                          <div
                            key={dl.id}
                            draggable={false}
                            onMouseDown={(ev) => beginDesktopDownloadDrag(dl, ev)}
                            title={
                              !mobile && dl.status === 'completed' && dl.file_exists
                                ? 'Drag to Desktop or Explorer to copy file'
                                : undefined
                            }
                            className="flex flex-col gap-2 px-4 py-3 border-b border-[#22252f] last:border-b-0 nv-dl-item"
                          >
                            <div className="flex items-start justify-between gap-3">
                              <FileTypeIcon
                                downloadId={dl.id}
                                fileExists={dl.file_exists}
                                fileName={dl.file_name}
                                mimeType={dl.mime_type}
                                size="md"
                                className="mt-0.5"
                              />
                              <div className="min-w-0 flex-1">
                                {dl.can_open ? (
                                  <button
                                    type="button"
                                    onClick={() => void handleOpenDownload(dl)}
                                    className="text-left text-[13px] font-medium text-[#e6e8ed] hover:text-[#a5b4fc] hover:underline truncate max-w-full block"
                                    title={`Open ${dl.file_name}`}
                                  >
                                    {dl.file_name}
                                  </button>
                                ) : (
                                  <div className="text-[13px] text-[#e6e8ed] truncate">
                                    {dl.file_name}
                                  </div>
                                )}
                                <div className="text-[11.5px] text-[#7f8594] truncate mt-0.5">
                                  <span className={statusColor}>{statusText}</span>
                                  {fileTypeLabel ? ` · ${fileTypeLabel}` : ''}
                                  {sizeText ? ` · ${sizeText}` : ''}
                                  {source ? ` · ${source}` : ''}
                                </div>
                                {dl.path && !mobile && (
                                  <div className="text-[11px] text-[#666c7a] truncate mt-0.5">
                                    {dl.path}
                                  </div>
                                )}
                                {dl.error && (
                                  <div className="text-[11.5px] text-[#b38a8a] mt-0.5 break-words">
                                    {dl.error}
                                  </div>
                                )}
                              </div>
                            </div>
                            {(running || dl.status === 'completed') && (
                              <div className="w-full h-[3px] rounded-full bg-white/[0.06] overflow-hidden">
                                {dl.status === 'completed' || pct !== null ? (
                                  <div
                                    className={`h-full rounded-full transition-[width] duration-300 ease-out ${
                                      dl.status === 'completed'
                                        ? isMissing
                                          ? 'bg-[#8c5a5a]/70'
                                          : 'bg-emerald-400/85'
                                        : 'bg-emerald-400/85'
                                    }`}
                                    style={{ width: `${dl.status === 'completed' ? 100 : pct}%` }}
                                  />
                                ) : (
                                  <div className="nv-dl-indeterminate h-full w-1/3 rounded-full bg-emerald-400/50" />
                                )}
                              </div>
                            )}
                            {showActions && (
                              <div className="flex items-center gap-1 flex-wrap -ml-2">
                                {dl.can_open && (
                                  <button
                                    type="button"
                                    onClick={() => void handleOpenDownload(dl)}
                                    className={actionBtn}
                                  >
                                    Open
                                  </button>
                                )}
                                {mobile && dl.can_open && (
                                  <>
                                    <button
                                      type="button"
                                      onClick={() => void handleOpenDownloadWith(dl)}
                                      className={actionBtn}
                                    >
                                      Open with
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() => void handleShareDownload(dl)}
                                      className={actionBtn}
                                    >
                                      Share
                                    </button>
                                  </>
                                )}
                                {!mobile && dl.can_show_in_folder && (
                                  <button
                                    type="button"
                                    onClick={() => void handleShowInFolder(dl)}
                                    className={actionBtn}
                                  >
                                    Show in folder
                                  </button>
                                )}
                                <button
                                  type="button"
                                  onClick={() => void handleCopyDownloadUrl(dl)}
                                  className={actionBtn}
                                >
                                  Copy URL
                                </button>
                                {dl.can_retry && (
                                  <button
                                    type="button"
                                    onClick={() => void handleRetryDownload(dl)}
                                    className={actionBtn}
                                  >
                                    Retry
                                  </button>
                                )}
                                <button
                                  type="button"
                                  onClick={() => void handleRemoveDownload(dl)}
                                  className={actionBtn}
                                >
                                  Remove from history
                                </button>
                                {!mobile && dl.file_exists && (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setConfirmDownloadAction({ id: dl.id, kind: 'delete' })
                                    }
                                    className={`${actionBtn} hover:!text-[#e0a0a0]`}
                                  >
                                    Delete file
                                  </button>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  ));
                })()}
              </Card>
            </section>
          )}
        </main>
      </div>

      <div
        className={`fixed bottom-5 right-5 bg-[#1f222b] border border-[#353947] text-[#e4e6eb] px-4 py-2 rounded-lg text-[12.5px] pointer-events-none transition-all duration-150 z-50 ${
          toastMsg ? 'opacity-100 translate-y-0' : 'opacity-0 translate-y-2'
        }`}
      >
        {toastMsg || 'Saved'}
      </div>

      {confirmDownloadAction && (() => {
        const dl = downloads.find((d) => d.id === confirmDownloadAction.id);
        if (!dl) return null;
        const isDelete = confirmDownloadAction.kind === 'delete';
        return (
          <div
            className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
            role="dialog"
            aria-modal="true"
            aria-label={isDelete ? 'Confirm delete file' : 'Confirm open executable'}
            onClick={() => setConfirmDownloadAction(null)}
          >
            <div
              className="w-full max-w-[420px] rounded-xl border border-[#343846] bg-[#1a1d25] p-5 shadow-2xl"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="text-[14px] font-semibold text-[#e6e8ed]">
                {isDelete ? 'Delete downloaded file?' : 'Open executable file?'}
              </div>
              <div className="text-[12.5px] text-[#a7adbc] mt-2 break-words">
                {isDelete ? (
                  <>
                    This permanently deletes <span className="text-[#e6e8ed] break-all">{dl.file_name}</span> from disk and removes it from download history. This cannot be undone.
                  </>
                ) : (
                  <>
                    <span className="text-[#e6e8ed] break-all">{dl.file_name}</span> is an executable or script. Opening it may run code on your computer. Only open files from sources you trust.
                  </>
                )}
              </div>
              {isDelete && dl.path && (
                <div className="text-[11px] text-[#7f8594] mt-2 break-all">{dl.path}</div>
              )}
              <div className="flex justify-end gap-2 mt-4">
                <button
                  type="button"
                  onClick={() => setConfirmDownloadAction(null)}
                  className="h-9 px-3.5 rounded-full border border-[#343846] text-[#c9cdd8] text-[12px] hover:bg-white/5 transition-colors"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={() => {
                    if (isDelete) void handleDeleteDownload(dl);
                    else {
                      setConfirmDownloadAction(null);
                      void nuvoraApi.openDownloadFile(dl.id, true).then((res) => {
                        showToast(res.ok ? 'Opened file' : res.error || 'Could not open file');
                        void loadDownloads();
                      });
                    }
                  }}
                  className={`h-9 px-3.5 rounded-full font-semibold text-[12px] ${
                    isDelete
                      ? 'bg-[#b45353] text-white hover:bg-[#c45f5f]'
                      : 'bg-[#a5b4fc] text-[#111318]'
                  }`}
                >
                  {isDelete ? 'Delete file' : 'Open anyway'}
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {importModalOpen && (
        <WelcomeModal
          mode="import-only"
          onComplete={() => {
            setImportModalOpen(false);
            void loadBookmarks();
            void loadHistory(historySearch);
          }}
        />
      )}
    </div>
  );
};

const MobilePill: React.FC<{ active: boolean; label: string; onClick: () => void }> = ({
  active,
  label,
  onClick,
}) => (
  <button
    type="button"
    onClick={onClick}
    className={`h-8 px-3.5 rounded-full text-[12px] font-medium shrink-0 transition-colors ${
      active
        ? 'bg-[#a5b4fc]/20 text-[#c7d2fe] border border-[#a5b4fc]/35'
        : 'bg-[#1a1c24] text-[#9ea4b3] border border-[#282c38]'
    }`}
  >
    {label}
  </button>
);

const NavBtn: React.FC<{
  active: boolean;
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
}> = ({ active, icon, label, onClick }) => (
  <button
    type="button"
    onClick={onClick}
    className={`flex items-center gap-3 h-[38px] px-3.5 rounded-lg text-[13.5px] font-medium text-left transition-colors ${
      active
        ? 'bg-[#a5b4fc]/15 text-[#c7d2fe]'
        : 'text-[#a0a6b3] hover:bg-white/[0.05] hover:text-[#e4e6eb]'
    }`}
  >
    {icon}
    <span>{label}</span>
  </button>
);

const SectionTitle: React.FC<{ children: React.ReactNode; className?: string }> = ({
  children,
  className = '',
}) => <h2 className={`text-[15px] font-semibold text-[#f1f3f7] pl-0.5 ${className}`}>{children}</h2>;

const Card: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div className="bg-[#16181e] border border-[#232630] rounded-[10px] overflow-hidden">
    {children}
  </div>
);

const Row: React.FC<{
  label: string;
  sub?: string;
  children: React.ReactNode;
}> = ({ label, sub, children }) => (
  <div className="flex items-center justify-between gap-3.5 min-h-[54px] px-4 py-3 border-b border-[#22252f] last:border-b-0">
    <div className="flex flex-col gap-0.5 min-w-0">
      <div className="text-[13.5px] text-[#e6e8ed]">{label}</div>
      {sub && <div className="text-[12px] text-[#8c92a0]">{sub}</div>}
    </div>
    {children}
  </div>
);

const Toggle: React.FC<{ checked: boolean; onChange: (v: boolean) => void }> = ({
  checked,
  onChange,
}) => (
  <label className="relative w-10 h-[22px] shrink-0 cursor-pointer">
    <input
      type="checkbox"
      checked={checked}
      onChange={(e) => onChange(e.target.checked)}
      className="sr-only peer"
    />
    <span className="absolute inset-0 rounded-full bg-[#363945] peer-checked:bg-[#a5b4fc] transition-colors before:content-[''] before:absolute before:w-4 before:h-4 before:left-[3px] before:top-[3px] before:rounded-full before:bg-[#e4e6eb] peer-checked:before:translate-x-[18px] peer-checked:before:bg-[#14161d] before:transition-all" />
  </label>
);

const Select: React.FC<{
  value: string;
  onChange: (v: string) => void;
  options: [string, string][];
}> = ({ value, onChange, options }) => (
  <select
    value={value}
    onChange={(e) => onChange(e.target.value)}
    className="h-9 min-w-[145px] sm:min-w-[215px] rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc] cursor-pointer"
  >
    {options.map(([val, lbl]) => (
      <option key={val} value={val}>
        {lbl}
      </option>
    ))}
  </select>
);
