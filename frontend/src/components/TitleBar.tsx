import React, { useEffect, useRef } from 'react';
import type { AppSettings, TabInfo, WindowAction } from '../types/browser';
import { sendCommand } from '../bridge/ipc';
import { TabBar } from './TabBar';
import { WindowControls } from './WindowControls';

interface TitleBarProps {
  tabs: TabInfo[];
  activeId: number | null;
  closingIds: Set<number>;
  maximized: boolean;
  settings: AppSettings;
  onRequestClose: (id: number) => void;
}

export function isInteractiveCaptionElement(el: EventTarget | null): boolean {
  if (!(el instanceof Element)) return false;
  return Boolean(
    el.closest('[data-tab-item], button, input, a, [data-omnibox], .win-ctrls, [data-bm-item]')
  );
}

export function detectTopResizeEdge(clientX: number, clientY: number, maximized: boolean, target: EventTarget | null): WindowAction | null {
  if (maximized || clientY > 4) return null;
  if (target instanceof Element && target.closest('.win-ctrls')) return null;
  if (clientX <= 8) return 'resize_nw';
  if (clientX >= window.innerWidth - 8) return 'resize_ne';
  return 'resize_n';
}

export const TitleBar: React.FC<TitleBarProps> = ({
  tabs,
  activeId,
  closingIds,
  maximized,
  settings,
  onRequestClose,
}) => {
  const dragOrigin = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    const onMove = (ev: MouseEvent) => {
      if (dragOrigin.current) {
        if ((ev.buttons & 1) === 0) {
          dragOrigin.current = null;
        } else if (Math.hypot(ev.screenX - dragOrigin.current.x, ev.screenY - dragOrigin.current.y) >= 3) {
          dragOrigin.current = null;
          sendCommand({ type: 'Window', action: 'drag' });
          return;
        }
      }
      const edge = detectTopResizeEdge(ev.clientX, ev.clientY, maximized, ev.target);
      document.body.style.cursor =
        edge === 'resize_nw'
          ? 'nwse-resize'
          : edge === 'resize_ne'
          ? 'nesw-resize'
          : edge === 'resize_n'
          ? 'ns-resize'
          : '';
    };
    const clearDrag = () => {
      dragOrigin.current = null;
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', clearDrag);
    window.addEventListener('blur', clearDrag);
    return () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', clearDrag);
      window.removeEventListener('blur', clearDrag);
    };
  }, [maximized]);

  if (settings.vertical_tabs) return null;

  const handleMouseDown = (ev: React.MouseEvent) => {
    if (ev.button !== 0) return;
    const edge = detectTopResizeEdge(ev.clientX, ev.clientY, maximized, ev.target);
    if (edge) {
      ev.preventDefault();
      sendCommand({ type: 'Window', action: edge });
      return;
    }
    if (isInteractiveCaptionElement(ev.target)) return;
    dragOrigin.current = { x: ev.screenX, y: ev.screenY };
  };

  const handleDoubleClick = (ev: React.MouseEvent) => {
    if (ev.button !== 0) return;
    if (detectTopResizeEdge(ev.clientX, ev.clientY, maximized, ev.target)) return;
    if (isInteractiveCaptionElement(ev.target)) return;
    dragOrigin.current = null;
    sendCommand({ type: 'Window', action: 'max' });
  };

  return (
    <header
      onMouseDown={handleMouseDown}
      onDoubleClick={handleDoubleClick}
      className="flex items-stretch h-[38px] pl-1.5 gap-[3px] bg-[var(--nv-strip)] select-none relative"
    >
      <TabBar
        tabs={tabs}
        activeId={activeId}
        closingIds={closingIds}
        maximized={maximized}
        settings={settings}
        onRequestClose={onRequestClose}
      />
      <WindowControls maximized={maximized} />
    </header>
  );
};
