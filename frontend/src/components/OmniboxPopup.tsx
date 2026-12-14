import React, { useEffect, useState } from 'react';
import type { OmniboxState, SuggestionItem } from '../types/browser';
import { getFaviconUrl, sendCommand } from '../bridge/ipc';
import { ClockIcon, GlobeIcon, SearchIcon, SettingsIcon, StarIcon } from './Icons';

export const OmniboxPopup: React.FC = () => {
  const [data, setData] = useState<OmniboxState>({ items: [], selected: 0 });

  useEffect(() => {
    window.renderOmni = (incoming: OmniboxState) => {
      setData({
        items: incoming.items || [],
        selected: typeof incoming.selected === 'number' ? incoming.selected : 0,
      });
    };
  }, []);

  const renderBadgeIcon = (item: SuggestionItem) => {
    if (item.kind === 'search') {
      return <SearchIcon className="w-[14px] h-[14px] text-[#9ca3b4]" />;
    }
    if (item.kind === 'command') {
      return <SettingsIcon className="w-[14px] h-[14px] text-[#a5b4fc]" />;
    }
    if (item.kind === 'bookmark') {
      return <StarIcon filled className="w-[14px] h-[14px] text-[#a5b4fc]" />;
    }
    const fav = item.value.startsWith('http') ? getFaviconUrl(item.value) : null;
    if (fav) {
      return <img src={fav} alt="" className="w-[15px] h-[15px] rounded-[3px] object-contain" />;
    }
    if (item.kind === 'history') {
      return <ClockIcon className="w-[14px] h-[14px] text-[#9ca3b4]" />;
    }
    return <GlobeIcon className="w-[14px] h-[14px] text-[#9ca3b4]" />;
  };

  return (
    <div className="h-screen w-screen bg-[#15171e] border border-[#2d313e] rounded-[11px] p-1.5 flex flex-col gap-[2px] select-none overflow-hidden">
      {data.items.map((item, idx) => {
        const active = idx === data.selected;
        return (
          <button
            key={`${item.kind}-${item.title}-${idx}`}
            type="button"
            onMouseDown={(e) => {
              e.preventDefault();
              sendCommand({ type: 'OmniboxPick', index: idx });
            }}
            className={`w-full h-[38px] px-2.5 rounded-[8px] flex items-center gap-2.5 text-left transition-colors ${
              active
                ? 'bg-[#a5b4fc]/16 text-[#f4f5f8]'
                : 'text-[#e2e5ec] hover:bg-white/[0.06]'
            }`}
          >
            <div
              className={`w-6 h-6 rounded-[6px] grid place-items-center shrink-0 ${
                active ? 'bg-[#a5b4fc]/20' : 'bg-white/[0.04]'
              }`}
            >
              {renderBadgeIcon(item)}
            </div>

            <div className="flex-1 min-w-0 flex items-center gap-2">
              <span className="text-[13px] font-medium truncate">{item.title}</span>
              <span className="text-[11.5px] text-[#858b9a] truncate">
                &mdash; {item.subtitle}
              </span>
            </div>

            {item.kind === 'command' && (
              <span className="text-[10.5px] font-semibold px-2 py-0.5 rounded-full bg-[#a5b4fc]/15 text-[#c7d2fe] border border-[#a5b4fc]/25 shrink-0">
                Quick Action
              </span>
            )}
            {item.kind === 'bookmark' && (
              <span className="text-[10.5px] px-2 py-0.5 rounded-full bg-white/[0.05] text-[#a5b4fc] shrink-0">
                Saved
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
};
