import React, { useCallback, useEffect, useState } from 'react';
import type { AppSettings, BookmarkItem, HistoryItem } from '../types/browser';
import { DEFAULT_SETTINGS, getFaviconUrl } from '../bridge/ipc';
import {
  BookmarkIcon,
  ClockIcon,
  CloseIcon,
  ContrastIcon,
  SearchIcon,
  ShieldIcon,
  UserIcon,
  WindowCardIcon,
} from './Icons';
import { WelcomeModal } from './WelcomeModal';

type SectionId = 'started' | 'appearance' | 'tabs' | 'privacy' | 'history' | 'bookmarks';

export const SettingsPanel: React.FC<{ initialSection?: SectionId }> = ({
  initialSection = 'started',
}) => {
  const [activeTab, setActiveTab] = useState<SectionId>(initialSection);
  const [cfg, setCfg] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [search, setSearch] = useState('');
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [bookmarks, setBookmarks] = useState<BookmarkItem[]>([]);
  const [bmTitle, setBmTitle] = useState('');
  const [bmUrl, setBmUrl] = useState('');
  const [importModalOpen, setImportModalOpen] = useState(false);
  const [toastMsg, setToastMsg] = useState<string | null>(null);

  const showToast = (msg: string) => {
    setToastMsg(msg);
    window.setTimeout(() => setToastMsg((cur) => (cur === msg ? null : cur)), 1500);
  };

  const loadHistory = useCallback(async () => {
    try {
      const list: HistoryItem[] = await fetch('/api/history').then((r) => r.json());
      setHistory(list);
    } catch {}
  }, []);

  const loadBookmarks = useCallback(async () => {
    try {
      const list: BookmarkItem[] = await fetch('/api/bookmarks').then((r) => r.json());
      setBookmarks(list);
    } catch {}
  }, []);

  useEffect(() => {
    fetch('/api/settings')
      .then((r) => r.json())
      .then((d: AppSettings) => setCfg({ ...DEFAULT_SETTINGS, ...d }))
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (activeTab === 'history') loadHistory();
    if (activeTab === 'bookmarks') loadBookmarks();
  }, [activeTab, loadHistory, loadBookmarks]);

  const updateCfg = async (patch: Partial<AppSettings>) => {
    const next = { ...cfg, ...patch };
    setCfg(next);
    await fetch('/api/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(next),
    });
    showToast('Settings updated');
  };

  const clearAllHistory = async () => {
    await fetch('/api/history/clear', { method: 'POST' });
    showToast('Browsing history cleared');
    loadHistory();
  };

  const handleAddBookmark = async (e: React.FormEvent) => {
    e.preventDefault();
    const title = bmTitle.trim();
    let url = bmUrl.trim();
    if (!title || !url) return;
    if (!/^https?:\/\//i.test(url)) url = `https://${url}`;
    await fetch('/api/bookmarks/add', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ title, url }),
    });
    setBmTitle('');
    setBmUrl('');
    showToast('Bookmark added');
    loadBookmarks();
  };

  const q = search.trim().toLowerCase();
  const matchesQuery = (text: string) => !q || text.toLowerCase().includes(q);
  const showSec = (sec: SectionId) => (q ? sec !== 'history' && sec !== 'bookmarks' : activeTab === sec);

  const pageTitle =
    activeTab === 'history' ? 'History' : activeTab === 'bookmarks' ? 'Bookmarks' : 'Settings';

  return (
    <div className="min-h-screen bg-[#0e0f12] text-[#e4e6eb] text-[13.5px]">
      <header className="sticky top-0 z-10 h-14 bg-[#121318] border-b border-[#22252e] flex items-center justify-between px-7">
        <div className="flex items-center gap-2.5 text-[16px] font-semibold text-[#f3f4f6]">
          <img src="/logo.png" alt="Nuvora" className="w-[22px] h-[22px]" />
          <span>{pageTitle}</span>
        </div>

        <div className="w-[340px] h-9 rounded-full bg-[#1a1c23] border border-[#2c303b] focus-within:border-[#a5b4fc] flex items-center px-3.5 gap-2.5 transition-colors">
          <SearchIcon className="w-[15px] h-[15px] text-[#8b919e] shrink-0" />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search settings"
            autoComplete="off"
            className="flex-1 bg-transparent border-0 outline-none text-[#f3f4f6] text-[13px]"
          />
        </div>
      </header>

      <div className="flex max-w-[1060px] mx-auto px-5 pt-6 pb-16 gap-9">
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
        </aside>

        <main className="flex-1 max-w-[680px] flex flex-col gap-7">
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
                      onBlur={() => updateCfg({ profile_name: cfg.profile_name })}
                      placeholder="Profile name"
                      className="h-9 w-[215px] rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc]"
                    />
                  </Row>
                )}

                {matchesQuery('Default browser make nuvora main') && (
                  <Row
                    label="Default browser"
                    sub="Register Nuvora and open Windows Default Apps to make Nuvora your main browser"
                  >
                    <button
                      type="button"
                      onClick={async () => {
                        const r = await fetch('/api/system/default-browser', { method: 'POST' }).then((x) =>
                          x.json()
                        );
                        showToast(
                          r.ok
                            ? 'Opened Windows Default Apps — select Nuvora'
                            : 'Could not open Windows Default Apps'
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
                    label="Import bookmarks and browsing data"
                    sub="Import bookmarks & history from Chrome, Edge, Brave, or an HTML file"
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
                  <div className="flex flex-col gap-3 px-4.5 py-3.5 border-b border-[#22252f] last:border-b-0">
                    <div className="text-[13.5px] text-[#e6e8ed]">On startup</div>
                    <div className="flex flex-col gap-2.5 pl-1">
                      {(
                        [
                          ['newtab', 'Open the new tab page'],
                          ['continue', 'Continue where you left off'],
                          ['custom', 'Open a specific page or set of pages'],
                        ] as const
                      ).map(([val, lbl]) => (
                        <label key={val} className="flex items-center gap-3 cursor-pointer text-[13px] text-[#dcdfe6]">
                          <input
                            type="radio"
                            name="startup_mode"
                            checked={cfg.startup_mode === val}
                            onChange={() => updateCfg({ startup_mode: val })}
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
                          onBlur={() => updateCfg({ startup_urls: cfg.startup_urls })}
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
                      onChange={(v) => updateCfg({ newtab_shows: v as AppSettings['newtab_shows'] })}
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
                      className="h-[34px] px-4 rounded-full border border-[#363a47] bg-[#1e2029] hover:bg-[#272a35] text-[#e4e6eb] text-[12.5px] font-medium inline-flex items-center no-underline transition-colors"
                    >
                      Open New Tab
                    </a>
                  </Row>
                )}
                {matchesQuery('Search engine address bar google duckduckgo brave bing') && (
                  <Row
                    label="Search engine used in the address bar"
                    sub="Applies to both the top omnibox and the New Tab search bar"
                  >
                    <Select
                      value={cfg.search_engine}
                      onChange={(v) => updateCfg({ search_engine: v as AppSettings['search_engine'] })}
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
                      onChange={(v) => updateCfg({ theme: v as AppSettings['theme'] })}
                      options={[
                        ['dark', 'Dark'],
                        ['midnight', 'Midnight OLED'],
                        ['light', 'Light'],
                      ]}
                    />
                  </Row>
                )}
                {matchesQuery('Bookmarks bar always never new tab') && (
                  <Row label="Bookmarks bar">
                    <Select
                      value={cfg.bookmarks_bar}
                      onChange={(v) => updateCfg({ bookmarks_bar: v as AppSettings['bookmarks_bar'] })}
                      options={[
                        ['newtab', 'Only show on New Tab page'],
                        ['always', 'Always'],
                        ['never', 'Never'],
                      ]}
                    />
                  </Row>
                )}
                {matchesQuery('Show tab search button') && (
                  <Row label="Show tab search button">
                    <Toggle
                      checked={cfg.show_tab_search}
                      onChange={(v) => updateCfg({ show_tab_search: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Show home button') && (
                  <Row label="Show home button" sub={cfg.show_home_button ? 'Enabled' : 'Disabled'}>
                    <Toggle
                      checked={cfg.show_home_button}
                      onChange={(v) => updateCfg({ show_home_button: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Show autocomplete suggestions address bar history bookmarks') && (
                  <div className="flex flex-col gap-3 px-4.5 py-3.5 border-b border-[#22252f] last:border-b-0">
                    <div className="flex items-center justify-between">
                      <span className="text-[13.5px] text-[#e6e8ed]">
                        Show autocomplete suggestions in address bar
                      </span>
                      <Toggle
                        checked={cfg.autocomplete}
                        onChange={(v) => updateCfg({ autocomplete: v })}
                      />
                    </div>
                    <div
                      className={`flex flex-col gap-2.5 pl-7 transition-opacity ${
                        cfg.autocomplete ? 'opacity-100' : 'opacity-45 pointer-events-none'
                      }`}
                    >
                      {(
                        [
                          ['ac_history', 'Browsing History'],
                          ['ac_bookmarks', 'Bookmarks'],
                          ['ac_quick_cmds', 'Quick commands'],
                        ] as const
                      ).map(([k, lbl]) => (
                        <label key={k} className="flex items-center gap-3 cursor-pointer text-[13px] text-[#dcdfe6]">
                          <input
                            type="checkbox"
                            checked={cfg[k]}
                            onChange={(e) => updateCfg({ [k]: e.target.checked })}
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
                      onChange={(v) => updateCfg({ vertical_tabs: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Always hide tab close button') && (
                  <Row label="Always hide tab close button">
                    <Toggle
                      checked={cfg.hide_tab_close}
                      onChange={(v) => updateCfg({ hide_tab_close: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Allow middle button click to close tabs') && (
                  <Row label="Allow middle button click to close tabs">
                    <Toggle
                      checked={cfg.middle_click_close}
                      onChange={(v) => updateCfg({ middle_click_close: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Use scrollable tab strip') && (
                  <Row label="Use scrollable tab strip">
                    <Toggle
                      checked={cfg.scrollable_tabs}
                      onChange={(v) => updateCfg({ scrollable_tabs: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Tab hover mode card none') && (
                  <Row label="Tab hover mode">
                    <Select
                      value={cfg.tab_hover_mode}
                      onChange={(v) => updateCfg({ tab_hover_mode: v as AppSettings['tab_hover_mode'] })}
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
                      onChange={(v) => updateCfg({ inactive_tabs_dim: v })}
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
                    label="Trackers & ads blocking (Chromium Sub-Resource Filter)"
                    sub="Intercepts network requests and hides cosmetic ad elements via adblock-rust"
                  >
                    <Toggle
                      checked={cfg.adblock_enabled}
                      onChange={(v) => updateCfg({ adblock_enabled: v })}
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
                      onChange={(v) => updateCfg({ https_upgrade: v })}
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
                      onChange={(v) => updateCfg({ strip_tracking: v })}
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
                      onChange={(v) => updateCfg({ clear_on_exit: v })}
                    />
                  </Row>
                )}
                {matchesQuery('Delete browsing data clear history') && (
                  <Row
                    label="Delete browsing data"
                    sub="Immediately clear all stored browsing history from SQLite"
                  >
                    <button
                      type="button"
                      onClick={clearAllHistory}
                      className="h-[34px] px-4 rounded-full border border-[#5b2630] bg-[#1e2029] hover:bg-rose-500/15 text-rose-300 text-[12.5px] font-medium transition-colors"
                    >
                      Clear browsing history
                    </button>
                  </Row>
                )}
              </Card>
            </section>
          )}

          {!q && activeTab === 'history' && (
            <section className="flex flex-col gap-3">
              <div className="flex justify-between items-center">
                <SectionTitle>Browsing History</SectionTitle>
                <button
                  type="button"
                  onClick={clearAllHistory}
                  className="h-[34px] px-4 rounded-full border border-[#5b2630] bg-[#1e2029] hover:bg-rose-500/15 text-rose-300 text-[12.5px] font-medium transition-colors"
                >
                  Clear all history
                </button>
              </div>
              <Card>
                {history.length === 0 ? (
                  <div className="p-7 text-center text-[#7f8594] text-[13px]">
                    No browsing history recorded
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
                        className="flex items-center gap-3 px-4.5 py-2.5 border-b border-[#22252f] last:border-b-0"
                      >
                        {fav && <img src={fav} alt="" className="w-4 h-4 rounded-[3px] shrink-0" />}
                        <div className="flex-1 min-w-0">
                          <a
                            href={h.url}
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
                            await fetch('/api/history/delete', { method: 'POST', body: String(h.id) });
                            loadHistory();
                          }}
                          className="w-7 h-7 rounded-md hover:bg-white/10 text-[#8c92a0] hover:text-white grid place-items-center"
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
                <form onSubmit={handleAddBookmark} className="flex items-center gap-2.5 px-4.5 py-3">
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
                    className="h-9 px-4 rounded-full bg-[#a5b4fc] hover:bg-[#b8c4fd] text-[#12141b] font-semibold text-[12.5px] transition-colors"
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
                    return (
                      <div
                        key={b.id}
                        className="flex items-center gap-3 px-4.5 py-2.5 border-b border-[#22252f] last:border-b-0"
                      >
                        {fav && <img src={fav} alt="" className="w-4 h-4 rounded-[3px] shrink-0" />}
                        <div className="flex-1 min-w-0">
                          <a
                            href={b.url}
                            className="block text-[13px] text-[#e6e8ed] hover:text-[#a5b4fc] truncate no-underline"
                          >
                            {b.title || b.url}
                          </a>
                          <div className="text-[11.5px] text-[#7f8594] truncate">{b.url}</div>
                        </div>
                        <button
                          type="button"
                          title="Delete bookmark"
                          onClick={async () => {
                            await fetch('/api/bookmarks/delete', { method: 'POST', body: String(b.id) });
                            loadBookmarks();
                          }}
                          className="w-7 h-7 rounded-md hover:bg-white/10 text-[#8c92a0] hover:text-white grid place-items-center"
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
        </main>
      </div>

      <div
        className={`fixed bottom-5 right-6 bg-[#1f222b] border border-[#353947] text-[#e4e6eb] px-4 py-2 rounded-lg text-[12.5px] pointer-events-none transition-all duration-150 ${
          toastMsg ? 'opacity-100 translate-y-0' : 'opacity-0 translate-y-2'
        }`}
      >
        {toastMsg || 'Saved'}
      </div>

      {importModalOpen && (
        <WelcomeModal
          mode="import-only"
          onComplete={() => {
            setImportModalOpen(false);
            loadBookmarks();
            loadHistory();
          }}
        />
      )}
    </div>
  );
};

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
  <div className="bg-[#16181e] border border-[#232630] rounded-[10px] overflow-hidden">{children}</div>
);

const Row: React.FC<{
  label: string;
  sub?: string;
  children: React.ReactNode;
}> = ({ label, sub, children }) => (
  <div className="flex items-center justify-between gap-4 min-h-[54px] px-4.5 py-3 border-b border-[#22252f] last:border-b-0">
    <div className="flex flex-col gap-0.5">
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
    className="h-9 min-w-[215px] rounded-lg border border-[#343846] bg-[#14161c] text-[#e6e8ed] px-3 text-[13px] outline-none focus:border-[#a5b4fc] cursor-pointer"
  >
    {options.map(([val, lbl]) => (
      <option key={val} value={val}>
        {lbl}
      </option>
    ))}
  </select>
);
