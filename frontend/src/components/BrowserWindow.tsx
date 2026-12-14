import React, { useCallback, useEffect, useRef, useState } from 'react';
import { sendCommand, useBrowserState } from '../bridge/ipc';
import { TitleBar } from './TitleBar';
import { TabBar } from './TabBar';
import { NavigationBar } from './NavigationBar';
import { BookmarkBar } from './BookmarkBar';
import { BrowserContent } from './BrowserContent';

interface BrowserWindowProps {
  verticalPaneOnly?: boolean;
}

export const BrowserWindow: React.FC<BrowserWindowProps> = ({ verticalPaneOnly = false }) => {
  const state = useBrowserState();
  const [closingIds, setClosingIds] = useState<Set<number>>(new Set());
  const stateRef = useRef(state);
  stateRef.current = state;

  const requestCloseTab = useCallback((id: number | null) => {
    if (id === null) return;
    const cur = stateRef.current;
    if (cur.tabs.length <= 1 || cur.settings.vertical_tabs) {
      sendCommand({ type: 'CloseTab', id });
      return;
    }
    setClosingIds((prev) => {
      if (prev.has(id)) return prev;
      const next = new Set(prev);
      next.add(id);
      return next;
    });
    sendCommand({ type: 'PreCloseTab', id });
    window.setTimeout(() => {
      setClosingIds((prev) => {
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
      sendCommand({ type: 'CloseTab', id });
    }, 130);
  }, []);

  useEffect(() => {
    window.animateClose = (id: number) => requestCloseTab(id);
  }, [requestCloseTab]);

  // Global mouse, wheel (Ctrl+Scroll zoom), and keyboard shortcuts on the Chrome surface
  useEffect(() => {
    const onMouseDown = (ev: MouseEvent) => {
      if (!(ev.target instanceof Element && ev.target.closest('#menuBtn'))) {
        sendCommand({ type: 'Menu', action: 'close' });
      }
      if (!(ev.target instanceof Element && ev.target.closest('[data-omnibox="1"]'))) {
        sendCommand({ type: 'OmniboxClose' });
      }
    };
    const onMouseUp = (ev: MouseEvent) => {
      if (ev.button === 3) {
        ev.preventDefault();
        sendCommand({ type: 'Back' });
      } else if (ev.button === 4) {
        ev.preventDefault();
        sendCommand({ type: 'Forward' });
      }
    };

    let wheelAcc = 0;
    let wheelTs = 0;
    const onWheel = (ev: WheelEvent) => {
      if (!ev.ctrlKey) return;
      ev.preventDefault();
      ev.stopPropagation();
      const now = performance.now();
      if (now - wheelTs > 250) wheelAcc = 0;
      wheelTs = now;
      wheelAcc += ev.deltaY;
      if (Math.abs(wheelAcc) >= 35) {
        sendCommand({ type: 'Zoom', action: wheelAcc < 0 ? 'in' : 'out' });
        wheelAcc = 0;
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      const k = (e.key || '').toLowerCase();
      const code = e.code || '';
      if (e.key === 'F5') {
        e.preventDefault();
        sendCommand({ type: 'Reload' });
        return;
      }
      if (e.key === 'F6') {
        e.preventDefault();
        window.focusUrl?.();
        return;
      }
      if (e.key === 'F11') {
        e.preventDefault();
        sendCommand({ type: 'Fullscreen' });
        return;
      }
      if (e.key === 'F12') {
        e.preventDefault();
        sendCommand({ type: 'DevTools' });
        return;
      }
      if (e.key === 'Escape' && document.activeElement?.tagName !== 'INPUT') {
        sendCommand({ type: 'Menu', action: 'close' });
        sendCommand({ type: 'Stop' });
        return;
      }
      if (e.altKey && !e.ctrlKey && !e.metaKey) {
        if (k === 'd') {
          e.preventDefault();
          window.focusUrl?.();
        } else if (e.key === 'ArrowLeft') {
          e.preventDefault();
          sendCommand({ type: 'Back' });
        } else if (e.key === 'ArrowRight') {
          e.preventDefault();
          sendCommand({ type: 'Forward' });
        }
        return;
      }
      if (!e.ctrlKey || e.altKey) return;

      if (e.key === 'Tab' || e.key === 'PageDown' || e.key === 'PageUp') {
        e.preventDefault();
        sendCommand({ type: 'CycleTab', delta: e.shiftKey || e.key === 'PageUp' ? -1 : 1 });
        return;
      }
      if (e.key === 'F4') {
        e.preventDefault();
        requestCloseTab(stateRef.current.active);
        return;
      }
      if (e.key === 'Delete' && e.shiftKey) {
        e.preventDefault();
        sendCommand({ type: 'ClearData' });
        return;
      }

      let handled = true;
      if ((k === 'i' || k === 'j' || k === 'c') && e.shiftKey) sendCommand({ type: 'DevTools' });
      else if (k === 't' && e.shiftKey) sendCommand({ type: 'ReopenClosed' });
      else if (k === 't') sendCommand({ type: 'NewTab', private: false });
      else if (k === 'n' && e.shiftKey) sendCommand({ type: 'NewTab', private: true });
      else if (k === 'n') sendCommand({ type: 'NewWindow' });
      else if (k === 'w') requestCloseTab(stateRef.current.active);
      else if (k === 'l') window.focusUrl?.();
      else if (k === 'r') sendCommand({ type: 'Reload' });
      else if (k === 'h') sendCommand({ type: 'OpenInternal', page: 'history' });
      else if (k === 'j') sendCommand({ type: 'Downloads' });
      else if (k === 'p') sendCommand({ type: 'Print' });
      else if (k === 'b' && e.shiftKey) sendCommand({ type: 'ToggleBookmarksBar' });
      else if (k === 'b' || (k === 'o' && e.shiftKey)) sendCommand({ type: 'OpenInternal', page: 'bookmarks' });
      else if (k === 'd') sendCommand({ type: 'ToggleBookmark' });
      else if (k === ',') sendCommand({ type: 'OpenInternal', page: 'settings' });
      else if (k === '=' || k === '+' || code === 'Equal' || code === 'NumpadAdd') sendCommand({ type: 'Zoom', action: 'in' });
      else if (k === '-' || k === '_' || code === 'Minus' || code === 'NumpadSubtract') sendCommand({ type: 'Zoom', action: 'out' });
      else if (k === '0' || code === 'Digit0' || code === 'Numpad0') sendCommand({ type: 'Zoom', action: 'reset' });
      else if (k >= '1' && k <= '9') sendCommand({ type: 'SelectTabIndex', index: Number(k) });
      else handled = false;

      if (handled) e.preventDefault();
    };

    document.addEventListener('mousedown', onMouseDown, true);
    window.addEventListener('mouseup', onMouseUp, true);
    window.addEventListener('wheel', onWheel, { passive: false, capture: true });
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      document.removeEventListener('mousedown', onMouseDown, true);
      window.removeEventListener('mouseup', onMouseUp, true);
      window.removeEventListener('wheel', onWheel, { capture: true });
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [requestCloseTab]);

  const themeClass =
    state.settings.theme === 'midnight'
      ? 'theme-midnight'
      : state.settings.theme === 'light'
      ? 'theme-light'
      : '';

  if (verticalPaneOnly) {
    return (
      <div className={themeClass}>
        <TabBar
          tabs={state.tabs}
          activeId={state.active}
          closingIds={closingIds}
          maximized={state.maximized}
          vertical
          settings={state.settings}
          onRequestClose={requestCloseTab}
        />
      </div>
    );
  }

  return (
    <div className={`flex flex-col h-screen overflow-hidden ${themeClass}`}>
      <TitleBar
        tabs={state.tabs}
        activeId={state.active}
        closingIds={closingIds}
        maximized={state.maximized}
        settings={state.settings}
        onRequestClose={requestCloseTab}
      />
      <NavigationBar state={state} />
      <BookmarkBar bookmarks={state.bookmarks} visible={state.show_bookmarks_bar} />
      <BrowserContent activeUrl={state.url} />
    </div>
  );
};
