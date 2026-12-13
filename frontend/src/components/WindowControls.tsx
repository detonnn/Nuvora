import React from 'react';
import { sendCommand } from '../bridge/ipc';

interface WindowControlsProps {
  maximized: boolean;
  className?: string;
}

export const WindowControls: React.FC<WindowControlsProps> = ({ maximized, className = '' }) => {
  return (
    <div className={`win-ctrls flex items-stretch h-full shrink-0 ml-auto select-none ${className}`}>
      <button
        type="button"
        onClick={() => sendCommand({ type: 'Window', action: 'min' })}
        title="Minimize"
        className="w-[46px] h-full grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] active:bg-white/10 transition-colors"
      >
        <svg viewBox="0 0 10 10" className="w-[10px] h-[10px] stroke-current fill-none" strokeWidth="1.1">
          <path d="M0 5h10" />
        </svg>
      </button>

      <button
        type="button"
        onClick={() => sendCommand({ type: 'Window', action: 'max' })}
        title={maximized ? 'Restore down' : 'Maximize'}
        className="w-[46px] h-full grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[var(--nv-hover)] hover:text-[var(--nv-fg)] active:bg-white/10 transition-colors"
      >
        {maximized ? (
          <svg viewBox="0 0 10 10" className="w-[10px] h-[10px] stroke-current fill-none" strokeWidth="1.1">
            <rect x="0.6" y="2.6" width="6.8" height="6.8" />
            <path d="M2.6 2.6V0.6h6.8v6.8h-2" />
          </svg>
        ) : (
          <svg viewBox="0 0 10 10" className="w-[10px] h-[10px] stroke-current fill-none" strokeWidth="1.1">
            <rect x="0.6" y="0.6" width="8.8" height="8.8" />
          </svg>
        )}
      </button>

      <button
        type="button"
        onClick={() => sendCommand({ type: 'Window', action: 'close' })}
        title="Close"
        className="w-[46px] h-full grid place-items-center text-[var(--nv-fg-muted)] hover:bg-[#e81123] hover:text-white active:bg-[#c42b1c] transition-colors"
      >
        <svg viewBox="0 0 10 10" className="w-[10px] h-[10px] stroke-current fill-none" strokeWidth="1.1">
          <path d="M0.7 0.7l8.6 8.6M9.3 0.7l-8.6 8.6" />
        </svg>
      </button>
    </div>
  );
};
