import React from 'react';
import type { BookmarkItem } from '../types/browser';
import { getFaviconUrl, sendCommand } from '../bridge/ipc';

interface BookmarkBarProps {
  bookmarks: BookmarkItem[];
  visible: boolean;
}

export const BookmarkBar: React.FC<BookmarkBarProps> = ({ bookmarks, visible }) => {
  if (!visible) return null;

  return (
    <div className="flex items-center gap-1 h-[28px] px-2.5 bg-[var(--nv-bar)] border-b border-[var(--nv-border-subtle)] overflow-x-auto no-scrollbar select-none">
      {bookmarks.length === 0 ? (
        <span className="text-[11px] text-[var(--nv-fg-muted)] opacity-75">
          Bookmarks you save with Ctrl+D or the star icon appear here
        </span>
      ) : (
        bookmarks.map((b) => {
          const fav = getFaviconUrl(b.url);
          return (
            <button
              key={b.id}
              type="button"
              data-bm-item="1"
              onClick={() => sendCommand({ type: 'Navigate', input: b.url })}
              onContextMenu={(ev) => {
                ev.preventDefault();
                sendCommand({ type: 'DeleteBookmark', id: b.id });
              }}
              title={`${b.url}\nRight-click to remove`}
              className="inline-flex items-center gap-1.5 h-[22px] px-2 rounded-[5px] text-[11.5px] text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] max-w-[175px] whitespace-nowrap transition-colors"
            >
              {fav && <img src={fav} alt="" className="w-[13px] h-[13px] rounded-[2px] shrink-0" />}
              <span className="truncate">{b.title || b.url}</span>
            </button>
          );
        })
      )}
    </div>
  );
};
