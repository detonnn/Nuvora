import React, { useEffect, useState } from 'react';
import { nuvoraApi } from '../bridge/api';
import { isAndroid } from '../platform';
import type { DetectedBrowser, ImportResult } from '../types/browser';
import { CloseIcon, DownloadIcon, GlobeIcon, ShieldIcon } from './Icons';

interface WelcomeModalProps {
  mode: 'first-run' | 'import-only';
  onComplete: () => void;
}

export const WelcomeModal: React.FC<WelcomeModalProps> = ({ mode, onComplete }) => {
  const mobile = isAndroid();
  const [browsers, setBrowsers] = useState<DetectedBrowser[]>([]);
  const [selectedBrowser, setSelectedBrowser] = useState<string>('');
  const [includeHistory, setIncludeHistory] = useState<boolean>(true);
  const [loadingDetect, setLoadingDetect] = useState<boolean>(!mobile);
  const [importing, setImporting] = useState<boolean>(false);
  const [defaultDone, setDefaultDone] = useState<boolean>(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (mobile) {
      setLoadingDetect(false);
      return;
    }
    nuvoraApi
      .detectInstalledBrowsers()
      .then((list) => {
        setBrowsers(list || []);
        if (list && list.length > 0) {
          const withBm = list.find((b) => b.bookmarks_count > 0) || list[0];
          setSelectedBrowser(withBm.id);
        }
      })
      .catch(() => {})
      .finally(() => setLoadingDetect(false));
  }, [mobile]);

  const handleSetDefaultBrowser = async () => {
    setErrorMsg(null);
    try {
      const res = await nuvoraApi.requestDefaultBrowser();
      if (res.ok) {
        setDefaultDone(true);
        setStatusMsg(
          mobile
            ? 'Select Nuvora in the Android Default Browser dialog to finish.'
            : 'Windows Default Apps opened — click "Set default" next to Nuvora to finish.'
        );
      } else {
        setErrorMsg(res.error || 'Could not open Default Apps settings.');
      }
    } catch {
      setErrorMsg('Could not open Default Apps settings.');
    }
  };

  const handleImportSelected = async () => {
    if (!selectedBrowser) return;
    setImporting(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const res: ImportResult = await nuvoraApi.runBrowserImport(selectedBrowser, includeHistory);
      if (res.ok) {
        const bm = res.bookmarks_imported || 0;
        const hi = res.history_imported || 0;
        setStatusMsg(
          `Imported ${bm} bookmark${bm === 1 ? '' : 's'}${
            includeHistory ? ` and ${hi} history items` : ''
          } from ${res.source_name || 'browser'}.`
        );
      } else {
        setErrorMsg(res.error || 'Import failed.');
      }
    } catch {
      setErrorMsg('Failed to import browser data.');
    } finally {
      setImporting(false);
    }
  };

  const handleHtmlUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setImporting(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const text = await file.text();
      const res: ImportResult = await nuvoraApi.importBookmarksHtml(text);
      if (res.ok) {
        const bm = res.bookmarks_imported || 0;
        setStatusMsg(`Imported ${bm} bookmark${bm === 1 ? '' : 's'} from ${file.name}.`);
      } else {
        setErrorMsg(res.error || 'Could not parse HTML bookmarks file.');
      }
    } catch {
      setErrorMsg('Failed to read HTML bookmarks file.');
    } finally {
      setImporting(false);
      e.target.value = '';
    }
  };

  return (
    <div className="fixed inset-0 z-40 bg-black/65 backdrop-blur-sm grid place-items-center p-4">
      <div className="nv-pop-enter w-full max-w-[510px] bg-[#161820]/98 border border-white/14 rounded-2xl shadow-[0_24px_64px_rgba(0,0,0,0.6)] overflow-hidden text-[#e6e8ef]">
        <div className="relative px-6 pt-6 pb-4 bg-gradient-to-b from-[#a5b4fc]/12 to-transparent border-b border-white/8 flex items-start justify-between gap-4">
          <div className="flex items-center gap-3.5">
            <div className="w-11 h-11 rounded-xl bg-[#1f222d] border border-white/12 grid place-items-center shrink-0 shadow-inner">
              <img src="/logo.png" alt="Nuvora" className="w-7 h-7 object-contain" />
            </div>
            <div>
              <h2 className="text-[17px] font-semibold text-white tracking-tight">
                {mode === 'first-run' ? 'Welcome to Nuvora' : 'Import Bookmarks & Data'}
              </h2>
              <p className="text-[12.5px] text-[#9ea4b3] mt-0.5">
                {mode === 'first-run'
                  ? 'Explore Beyond — fast, private browsing ready in seconds.'
                  : 'Bring your saved bookmarks into Nuvora.'}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onComplete}
            title="Close"
            className="w-7 h-7 rounded-lg bg-white/5 hover:bg-white/12 border border-white/10 grid place-items-center text-[#9ea4b3] hover:text-white transition-colors"
          >
            <CloseIcon className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="px-6 py-5 flex flex-col gap-4">
          {mode === 'first-run' && (
            <div className="rounded-xl bg-[#1c1f29] border border-white/10 p-4 flex items-center justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="w-9 h-9 rounded-lg bg-[#a5b4fc]/15 text-[#a5b4fc] grid place-items-center shrink-0 mt-0.5">
                  <GlobeIcon className="w-[18px] h-[18px]" />
                </div>
                <div>
                  <div className="text-[13.5px] font-semibold text-white">
                    Make Nuvora your default browser
                  </div>
                  <div className="text-[12px] text-[#949aa8] mt-0.5 leading-snug">
                    Open links from Discord, WhatsApp, and apps with Nuvora Shields active.
                  </div>
                </div>
              </div>

              <button
                type="button"
                onClick={() => void handleSetDefaultBrowser()}
                className={`h-9 px-3.5 rounded-lg text-[12.5px] font-semibold shrink-0 transition-colors ${
                  defaultDone
                    ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-400/30'
                    : 'bg-[#a5b4fc] hover:bg-[#b8c4fd] text-[#11131a]'
                }`}
              >
                {defaultDone ? 'Opened Settings' : 'Set as Default'}
              </button>
            </div>
          )}

          <div className="rounded-xl bg-[#1c1f29] border border-white/10 p-4 flex flex-col gap-3">
            <div className="flex items-start gap-3">
              <div className="w-9 h-9 rounded-lg bg-[#fb542b]/15 text-[#fb7150] grid place-items-center shrink-0 mt-0.5">
                <DownloadIcon className="w-[18px] h-[18px]" />
              </div>
              <div className="flex-1">
                <div className="text-[13.5px] font-semibold text-white">
                  Import from your previous browser
                </div>
                <div className="text-[12px] text-[#949aa8] mt-0.5">
                  {mobile
                    ? 'Select a standard bookmarks.html export file from Chrome, Firefox, or Brave.'
                    : 'Copy bookmarks & recent sites without affecting your old browser.'}
                </div>
              </div>
            </div>

            {loadingDetect ? (
              <div className="text-[12px] text-[#8d93a2] py-1">
                Scanning installed browsers...
              </div>
            ) : browsers.length > 0 ? (
              <div className="flex flex-col gap-2.5 pt-1">
                <div className="flex gap-2">
                  <select
                    value={selectedBrowser}
                    onChange={(e) => setSelectedBrowser(e.target.value)}
                    className="flex-1 h-9 rounded-lg border border-[#343846] bg-[#13151c] text-[#e6e8ef] px-3 text-[12.5px] outline-none focus:border-[#a5b4fc] cursor-pointer"
                  >
                    {browsers.map((b) => (
                      <option key={b.id} value={b.id}>
                        {b.name} ({b.profile}) — {b.bookmarks_count} bookmark
                        {b.bookmarks_count === 1 ? '' : 's'}
                      </option>
                    ))}
                  </select>

                  <button
                    type="button"
                    disabled={importing || !selectedBrowser}
                    onClick={() => void handleImportSelected()}
                    className="h-9 px-4 rounded-lg bg-white/10 hover:bg-white/16 border border-white/14 text-white font-medium text-[12.5px] disabled:opacity-50 transition-colors shrink-0"
                  >
                    {importing ? 'Importing...' : 'Import Now'}
                  </button>
                </div>

                <div className="flex items-center justify-between text-[12px] text-[#9da3b2] pt-0.5">
                  <label className="flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={includeHistory}
                      onChange={(e) => setIncludeHistory(e.target.checked)}
                      className="accent-[#a5b4fc] w-3.5 h-3.5 cursor-pointer"
                    />
                    <span>Also import recent browsing history</span>
                  </label>

                  <label className="text-[#a5b4fc] hover:underline cursor-pointer">
                    Or import HTML file...
                    <input
                      type="file"
                      accept=".html,.htm"
                      hidden
                      onChange={(e) => void handleHtmlUpload(e)}
                    />
                  </label>
                </div>
              </div>
            ) : (
              <div className="flex items-center justify-between gap-3 pt-1">
                <span className="text-[12px] text-[#8d93a2]">
                  Have a bookmarks.html export from another browser?
                </span>
                <label className="h-9 px-3.5 rounded-lg bg-white/10 hover:bg-white/16 border border-white/14 text-white font-medium text-[12px] inline-flex items-center cursor-pointer transition-colors shrink-0">
                  {importing ? 'Importing...' : 'Choose HTML File'}
                  <input
                    type="file"
                    accept=".html,.htm,text/html"
                    hidden
                    onChange={(e) => void handleHtmlUpload(e)}
                  />
                </label>
              </div>
            )}
          </div>

          {statusMsg && (
            <div className="rounded-lg bg-emerald-500/12 border border-emerald-400/25 px-3.5 py-2 text-[12px] text-emerald-200">
              {statusMsg}
            </div>
          )}
          {errorMsg && (
            <div className="rounded-lg bg-rose-500/12 border border-rose-400/25 px-3.5 py-2 text-[12px] text-rose-200">
              {errorMsg}
            </div>
          )}
        </div>

        <div className="px-6 py-3.5 bg-[#12141b] border-t border-white/8 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-[11.5px] text-[#8c92a2]">
            <ShieldIcon className="w-3.5 h-3.5 text-[#fb542b]" />
            <span>Nuvora Shields active by default</span>
          </div>

          <button
            type="button"
            onClick={onComplete}
            className="h-9 px-5 rounded-full bg-[#a5b4fc] hover:bg-[#b8c4fd] text-[#11131a] font-semibold text-[12.5px] transition-colors"
          >
            {mode === 'first-run' ? 'Start Exploring' : 'Done'}
          </button>
        </div>
      </div>
    </div>
  );
};
