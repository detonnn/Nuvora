import React from 'react';
import { createRoot } from 'react-dom/client';
import './index.css';
import { isAndroid } from './platform';
import { BrowserWindow } from './components/BrowserWindow';
import { ContextMenu } from './components/ContextMenu';
import { DownloadPopup } from './components/DownloadPopup';
import { NewTabPage } from './components/NewTabPage';
import { OmniboxPopup } from './components/OmniboxPopup';
import { SettingsPanel } from './components/SettingsPanel';
import { MobileBrowserShell } from './components/mobile/MobileBrowserShell';

function resolveSurface(): React.ReactNode {
  const params = new URLSearchParams(window.location.search);
  const surface = params.get('surface');
  const path = window.location.pathname.replace(/^\//, '');

  // Android Mobile adaptive shell (never renders desktop TitleBar / WindowControls / flyouts)
  if (isAndroid() || surface === 'mobile') {
    return <MobileBrowserShell />;
  }

  // Windows Desktop surfaces (preserved 100%)
  if (surface === 'chrome' || path === 'chrome') {
    const vtabs = params.get('vtabs') === '1';
    return <BrowserWindow verticalPaneOnly={vtabs} />;
  }
  if (surface === 'vtabs') {
    return <BrowserWindow verticalPaneOnly />;
  }
  if (surface === 'menu' || path === 'menu') {
    return <ContextMenu />;
  }
  if (surface === 'omnibox' || path === 'omnibox') {
    return <OmniboxPopup />;
  }
  if (surface === 'downloads-popup' || path === 'downloads-popup') {
    return <DownloadPopup />;
  }
  if (path === 'settings' || surface === 'settings') {
    return <SettingsPanel initialSection="started" />;
  }
  if (path === 'history' || surface === 'history') {
    return <SettingsPanel initialSection="history" />;
  }
  if (path === 'bookmarks' || surface === 'bookmarks') {
    return <SettingsPanel initialSection="bookmarks" />;
  }
  if (path === 'downloads' || surface === 'downloads') {
    return <SettingsPanel initialSection="downloads" />;
  }
  return <NewTabPage />;
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>{resolveSurface()}</React.StrictMode>
);
