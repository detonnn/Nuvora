import React from 'react';

interface BrowserContentProps {
  activeUrl: string;
}

/**
 * BrowserContent represents the boundary between Nuvora's React UI shell
 * and the native multi-process Chromium WebView2 content HWNDs positioned
 * directly beneath the chrome bar by the Rust window manager (`Browser::layout`).
 */
export const BrowserContent: React.FC<BrowserContentProps> = ({ activeUrl }) => {
  return (
    <main
      aria-label="Chromium Engine Viewport"
      data-engine-url={activeUrl}
      className="flex-1 w-full bg-[#101115] pointer-events-none"
    />
  );
};
