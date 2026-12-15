import React, { useState } from 'react';
import { nuvoraApi } from '../../bridge/api';
import { CheckIcon, GlobeIcon, PrivateIcon, ShieldIcon, WindowCardIcon } from '../Icons';

interface MobileOnboardingProps {
  onComplete: () => void;
}

export const MobileOnboarding: React.FC<MobileOnboardingProps> = ({ onComplete }) => {
  const [defaultPrompted, setDefaultPrompted] = useState(false);
  const [defaultNote, setDefaultNote] = useState<string | null>(null);

  const handleSetDefault = async () => {
    try {
      const res = await nuvoraApi.requestDefaultBrowser();
      setDefaultPrompted(true);
      setDefaultNote(
        res.ok
          ? 'Select Nuvora in the Android Default Browser prompt to open web links automatically.'
          : 'You can set Nuvora anytime in Android Settings → Apps → Default apps → Browser app.'
      );
    } catch {
      setDefaultNote(
        'You can set Nuvora anytime in Android Settings → Apps → Default apps → Browser app.'
      );
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-[#0b0c10]/95 backdrop-blur-md flex flex-col justify-between overflow-y-auto px-5 py-6 text-[#e4e6eb] select-none">
      <div className="max-w-[440px] w-full mx-auto flex-1 flex flex-col justify-center gap-5">
        {/* Brand Header */}
        <div className="flex flex-col items-center text-center gap-2.5 pt-2">
          <div className="w-16 h-16 rounded-2xl bg-gradient-to-br from-[#1d2030] to-[#12141c] border border-[#a5b4fc]/25 shadow-[0_12px_36px_rgba(165,180,252,0.16)] grid place-items-center">
            <img src="/logo.png" alt="Nuvora" className="w-10 h-10 object-contain" />
          </div>
          <div>
            <h1 className="text-[22px] font-bold tracking-tight text-white">
              Welcome to Nuvora
            </h1>
            <p className="text-[13.5px] font-medium text-[#a5b4fc] mt-0.5">
              Explore Beyond.
            </p>
          </div>
          <p className="text-[13px] text-[#9ca3b4] max-w-[340px] leading-relaxed">
            A minimalist, fast, privacy-first browser built for effortless one-handed mobile browsing.
          </p>
        </div>

        {/* Feature & Privacy Cards */}
        <div className="flex flex-col gap-2.5">
          <div className="rounded-2xl bg-[#151821] border border-white/10 p-3.5 flex items-start gap-3.5">
            <div className="w-10 h-10 rounded-xl bg-[#fb542b]/15 text-[#fb6844] grid place-items-center shrink-0">
              <ShieldIcon className="w-5 h-5" />
            </div>
            <div className="min-w-0">
              <div className="text-[13.5px] font-semibold text-white">
                Nuvora Shields Built In
              </div>
              <div className="text-[12px] text-[#949ba9] mt-0.5 leading-snug">
                Blocks intrusive ads &amp; trackers, strips click-tracking URL parameters, and upgrades HTTP links to HTTPS automatically.
              </div>
            </div>
          </div>

          <div className="rounded-2xl bg-[#151821] border border-white/10 p-3.5 flex items-start gap-3.5">
            <div className="w-10 h-10 rounded-xl bg-[#a5b4fc]/15 text-[#a5b4fc] grid place-items-center shrink-0">
              <WindowCardIcon className="w-5 h-5" />
            </div>
            <div className="min-w-0">
              <div className="text-[13.5px] font-semibold text-white">
                One-Handed Controls &amp; Smart Omnibox
              </div>
              <div className="text-[12px] text-[#949ba9] mt-0.5 leading-snug">
                Reach your address bar, live search suggestions, quick actions, and visual tab cards comfortably with one thumb.
              </div>
            </div>
          </div>

          <div className="rounded-2xl bg-[#151821] border border-white/10 p-3.5 flex items-start gap-3.5">
            <div className="w-10 h-10 rounded-xl bg-violet-400/15 text-violet-300 grid place-items-center shrink-0">
              <PrivateIcon className="w-5 h-5" />
            </div>
            <div className="min-w-0">
              <div className="text-[13.5px] font-semibold text-white">
                Private Browsing &amp; Local Storage
              </div>
              <div className="text-[12px] text-[#949ba9] mt-0.5 leading-snug">
                Bookmarks and history stay strictly on your device. Private tabs never save browsing history or search queries.
              </div>
            </div>
          </div>

          {/* Official Android Default Browser Guidance */}
          <div className="rounded-2xl bg-[#181b26] border border-[#a5b4fc]/25 p-3.5 flex items-center justify-between gap-3">
            <div className="flex items-center gap-3 min-w-0">
              <div className="w-9 h-9 rounded-xl bg-[#a5b4fc]/15 text-[#a5b4fc] grid place-items-center shrink-0">
                <GlobeIcon className="w-[18px] h-[18px]" />
              </div>
              <div className="min-w-0">
                <div className="text-[13px] font-semibold text-white">
                  Set Nuvora as default browser
                </div>
                <div className="text-[11.5px] text-[#949ba9] truncate">
                  Open links from messaging &amp; social apps with Shields on
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={handleSetDefault}
              className={`h-9 px-3.5 rounded-xl text-[12px] font-semibold shrink-0 flex items-center gap-1.5 transition-colors ${
                defaultPrompted
                  ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-400/30'
                  : 'bg-white/10 hover:bg-white/15 border border-white/15 text-white'
              }`}
            >
              {defaultPrompted && <CheckIcon className="w-3.5 h-3.5" />}
              <span>{defaultPrompted ? 'Prompted' : 'Choose'}</span>
            </button>
          </div>

          {defaultNote && (
            <div className="rounded-xl bg-[#a5b4fc]/10 border border-[#a5b4fc]/20 px-3.5 py-2 text-[11.5px] text-[#c7d2fe]">
              {defaultNote}
            </div>
          )}
        </div>
      </div>

      {/* Primary Action */}
      <div className="max-w-[440px] w-full mx-auto pt-4">
        <button
          type="button"
          onClick={onComplete}
          className="w-full h-12 rounded-2xl bg-[#a5b4fc] active:bg-[#8f9ff8] text-[#0e1017] font-semibold text-[14.5px] shadow-[0_10px_28px_rgba(165,180,252,0.25)] transition-colors"
        >
          Start Exploring
        </button>
      </div>
    </div>
  );
};
