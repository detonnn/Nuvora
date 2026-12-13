import React from 'react';
import type { AppSettings, TabInfo } from '../types/browser';
import { sendCommand } from '../bridge/ipc';
import { BrowserTab } from './BrowserTab';
import { ChevronDownIcon, PlusIcon } from './Icons';

interface TabBarProps {
  tabs: TabInfo[];
  activeId: number | null;
  closingIds: Set<number>;
  maximized: boolean;
  vertical?: boolean;
  settings: AppSettings;
  onRequestClose: (id: number) => void;
}

export const TabBar: React.FC<TabBarProps> = ({
  tabs,
  activeId,
  closingIds,
  maximized,
  vertical = false,
  settings,
  onRequestClose,
}) => {
  if (vertical) {
    return (
      <div className="flex flex-col h-screen bg-[var(--nv-strip)] border-r border-[var(--nv-border-subtle)] p-1.5 gap-[3px] overflow-y-auto select-none">
        {tabs.map((t) => (
          <BrowserTab
            key={t.id}
            tab={t}
            isActive={t.id === activeId}
            isClosing={closingIds.has(t.id)}
            maximized={maximized}
            vertical
            settings={settings}
            onRequestClose={onRequestClose}
          />
        ))}
        <button
          type="button"
          onClick={() => sendCommand({ type: 'NewTab', private: false })}
          className="flex items-center gap-2 h-[30px] px-2.5 mt-0.5 rounded-[7px] text-[12px] text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] transition-colors"
        >
          <PlusIcon className="w-[15px] h-[15px]" />
          <span>New tab</span>
        </button>
      </div>
    );
  }

  return (
    <>
      {settings.show_tab_search && (
        <button
          type="button"
          onClick={() => sendCommand({ type: 'OpenInternal', page: 'history' })}
          title="Search tabs & history (Ctrl+H)"
          className="w-[27px] h-[27px] self-end mb-1 rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0 transition-colors"
        >
          <ChevronDownIcon className="w-[15px] h-[15px]" />
        </button>
      )}

      <div
        className={`flex items-end gap-[2px] flex-1 min-w-0 h-full pr-4 ${
          maximized ? 'pt-[2px]' : 'pt-[6px]'
        } ${settings.scrollable_tabs ? 'overflow-x-auto no-scrollbar' : 'overflow-hidden'}`}
      >
        {tabs.map((t) => (
          <BrowserTab
            key={t.id}
            tab={t}
            isActive={t.id === activeId}
            isClosing={closingIds.has(t.id)}
            maximized={maximized}
            settings={settings}
            onRequestClose={onRequestClose}
          />
        ))}

        <button
          type="button"
          onClick={() => sendCommand({ type: 'NewTab', private: false })}
          title="New tab (Ctrl+T)"
          className="w-[27px] h-[27px] ml-0.5 mb-[3px] rounded-[7px] grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] shrink-0 transition-colors"
        >
          <PlusIcon className="w-[15px] h-[15px]" />
        </button>
      </div>
    </>
  );
};
