/**
 * Explicit Nuvora cross-platform runtime abstraction.
 * Distinguishes between Windows Desktop (Rust + WebView2) and Android Mobile (Kotlin + Android System WebView).
 */
export type NuvoraPlatform = 'desktop' | 'android';

declare global {
  interface Window {
    __NUVORA_PLATFORM?: NuvoraPlatform;
    __NUVORA_SESSION_TOKEN?: string;
    __NUVORA_API_TOKEN?: string;
    NuvoraAndroid?: {
      postMessage: (rawJson: string) => void;
    };
  }
}

export function detectPlatform(): NuvoraPlatform {
  if (typeof window === 'undefined') return 'desktop';
  if (window.__NUVORA_PLATFORM === 'android' || typeof window.NuvoraAndroid !== 'undefined') {
    return 'android';
  }
  try {
    const params = new URLSearchParams(window.location.search);
    if (params.get('platform') === 'android') {
      return 'android';
    }
  } catch {
    // Ignore URL parsing errors
  }
  return 'desktop';
}

export const PLATFORM: NuvoraPlatform = detectPlatform();
export const isAndroid = (): boolean => detectPlatform() === 'android';
export const isDesktop = (): boolean => detectPlatform() === 'desktop';
