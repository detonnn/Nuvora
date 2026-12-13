import React, { useEffect, useState } from 'react';
import type { HistoryItem, MenuState, UiCommand } from '../types/browser';
import { getFaviconUrl, sendCommand } from '../bridge/ipc';
import {
  BookmarkIcon,
  ChevronRightIcon,
  ClockIcon,
  DownloadIcon,
  FullscreenIcon,
  PlusIcon,
  PrintIcon,
  PrivateIcon,
  SearchIcon,
  SettingsIcon,
  TrashIcon,
  WindowCardIcon,
} from './Icons';

export const ContextMenu: React.FC = () => {
  const [zoom, setZoom] = useState(100);
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [subOpen, setSubOpen] = useState(false);

  useEffect(() => {
    window.renderMenu = (d: MenuState) => {
      setZoom(d.zoom || 100);
      setHistory(d.history || []);
      if (d.resetSub) setSubOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') sendCommand({ type: 'Menu', action: 'close' });
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const trigger = (cmd: UiCommand) => {
    setSubOpen(false);
    sendCommand({ type: 'Menu', action: 'close' });
    sendCommand(cmd);
  };

  const toggleHistoryFlyout = () => {
    const next = !subOpen;
    setSubOpen(next);
    sendCommand({ type: 'Menu', action: next ? 'expand' : 'collapse' });
  };

  return (
    <div className="flex h-screen border border-[#2e313c] bg-[#1a1c22] text-[#e4e6eb] text-[13px] select-none overflow-hidden">
      {subOpen && (
        <aside className="flex flex-col w-[292px] h-full bg-[#16181d] border-r border-[#2a2d36] py-1.5">
          <button
            type="button"
            onClick={() => trigger({ type: 'OpenInternal', page: 'history' })}
            className="flex items-center gap-3 h-[33px] px-3.5 hover:bg-white/[0.07] text-left transition-colors"
          >
            <ClockIcon className="w-[15px] h-[15px] shrink-0" />
            <span className="flex-1 truncate">Open history page</span>
            <span className="text-[#8e94a0] text-[11.5px]">Ctrl+H</span>
          </button>

          <div className="h-px bg-[#2a2d36] my-[5px]" />
          <div className="text-[11.5px] font-semibold text-[#9399a6] px-3.5 pt-2 pb-1 tracking-wide">
            Recent history
          </div>

          <div className="flex-1 overflow-y-auto">
            {history.length === 0 ? (
              <div className="p-3.5 text-[#7e8490] text-[12px]">No recent history yet</div>
            ) : (
              history.map((h) => {
                const fav = getFaviconUrl(h.url);
                return (
                  <button
                    key={h.id}
                    type="button"
                    title={h.url}
                    onClick={() => trigger({ type: 'Navigate', input: h.url })}
                    className="flex items-center gap-2.5 w-full h-8 px-3.5 text-[12.5px] hover:bg-white/[0.07] text-left transition-colors"
                  >
                    {fav && <img src={fav} alt="" className="w-3.5 h-3.5 rounded-[3px] shrink-0" />}
                    <span className="truncate text-[#dcdfe6]">{h.title || h.url}</span>
                  </button>
                );
              })
            )}
          </div>
        </aside>
      )}

      <div className="flex-1 flex flex-col py-1.5 min-w-[280px]">
        <MenuItem
          icon={<PlusIcon className="w-[15px] h-[15px]" />}
          label="New tab"
          shortcut="Ctrl+T"
          onClick={() => trigger({ type: 'NewTab', private: false })}
        />
        <MenuItem
          icon={<WindowCardIcon className="w-[15px] h-[15px]" />}
          label="New window"
          shortcut="Ctrl+N"
          onClick={() => trigger({ type: 'NewWindow' })}
        />
        <MenuItem
          icon={<PrivateIcon className="w-[15px] h-[15px]" />}
          label="New private tab"
          shortcut="Ctrl+Shift+N"
          onClick={() => trigger({ type: 'NewTab', private: true })}
        />

        <Divider />

        <button
          type="button"
          onClick={toggleHistoryFlyout}
          className={`flex items-center gap-3 h-[33px] px-3.5 text-left transition-colors ${
            subOpen ? 'bg-white/[0.07]' : 'hover:bg-white/[0.07]'
          }`}
        >
          <ClockIcon className="w-[15px] h-[15px] shrink-0" />
          <span className="flex-1 truncate">History</span>
          <ChevronRightIcon className="w-3.5 h-3.5 text-[#8e94a0]" />
        </button>

        <button
          type="button"
          onClick={() => trigger({ type: 'OpenInternal', page: 'bookmarks' })}
          className="flex items-center gap-3 h-[33px] px-3.5 hover:bg-white/[0.07] text-left transition-colors"
        >
          <BookmarkIcon className="w-[15px] h-[15px] shrink-0" />
          <span className="flex-1 truncate">Bookmarks</span>
          <ChevronRightIcon className="w-3.5 h-3.5 text-[#8e94a0]" />
        </button>

        <MenuItem
          icon={<DownloadIcon className="w-[15px] h-[15px]" />}
          label="Downloads"
          shortcut="Ctrl+J"
          onClick={() => trigger({ type: 'Downloads' })}
        />
        <MenuItem
          icon={<TrashIcon className="w-[15px] h-[15px]" />}
          label="Delete browsing data..."
          shortcut="Ctrl+Shift+Del"
          onClick={() => trigger({ type: 'ClearData' })}
        />

        <Divider />

        <div className="flex items-center gap-3 h-9 px-3.5">
          <SearchIcon className="w-[15px] h-[15px] shrink-0" />
          <span className="flex-1">Zoom</span>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => sendCommand({ type: 'Zoom', action: 'out' })}
              title="Zoom out"
              className="w-7 h-[26px] rounded-[5px] hover:bg-white/[0.09] grid place-items-center text-[15px]"
            >
              &minus;
            </button>
            <span className="w-11 text-center text-[12px] text-[#c7cbd4]">{zoom}%</span>
            <button
              type="button"
              onClick={() => sendCommand({ type: 'Zoom', action: 'in' })}
              title="Zoom in"
              className="w-7 h-[26px] rounded-[5px] hover:bg-white/[0.09] grid place-items-center text-[15px]"
            >
              +
            </button>
            <div className="w-px h-[18px] bg-[#2a2d36] mx-1" />
            <button
              type="button"
              onClick={() => trigger({ type: 'Fullscreen' })}
              title="Full screen (F11)"
              className="w-7 h-[26px] rounded-[5px] hover:bg-white/[0.09] grid place-items-center"
            >
              <FullscreenIcon className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <Divider />

        <MenuItem
          icon={<PrintIcon className="w-[15px] h-[15px]" />}
          label="Print..."
          shortcut="Ctrl+P"
          onClick={() => trigger({ type: 'Print' })}
        />
        <MenuItem
          icon={<SettingsIcon className="w-[15px] h-[15px]" />}
          label="Settings"
          onClick={() => trigger({ type: 'OpenInternal', page: 'settings' })}
        />
      </div>
    </div>
  );
};

const Divider = () => <div className="h-px bg-[#2a2d36] my-[5px]" />;

const MenuItem: React.FC<{
  icon: React.ReactNode;
  label: string;
  shortcut?: string;
  onClick: () => void;
}> = ({ icon, label, shortcut, onClick }) => (
  <button
    type="button"
    onClick={onClick}
    className="flex items-center gap-3 h-[33px] px-3.5 hover:bg-white/[0.07] text-left transition-colors"
  >
    {icon}
    <span className="flex-1 truncate">{label}</span>
    {shortcut && <span className="text-[#8e94a0] text-[11.5px]">{shortcut}</span>}
  </button>
);
