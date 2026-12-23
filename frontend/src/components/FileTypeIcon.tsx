import React, { useEffect, useState } from 'react';
import { nuvoraApi } from '../bridge/api';
import { isAndroid } from '../platform';

export type FileCategory =
  | 'apk'
  | 'exe'
  | 'pdf'
  | 'image'
  | 'audio'
  | 'video'
  | 'archive'
  | 'word'
  | 'sheet'
  | 'slide'
  | 'code'
  | 'generic';

const EXT_TO_CATEGORY: Record<string, FileCategory> = {
  apk: 'apk',
  xapk: 'apk',
  apks: 'apk',
  exe: 'exe',
  msi: 'exe',
  msix: 'exe',
  msixbundle: 'exe',
  appx: 'exe',
  bat: 'exe',
  cmd: 'exe',
  com: 'exe',
  scr: 'exe',
  ps1: 'exe',
  pdf: 'pdf',
  png: 'image',
  jpg: 'image',
  jpeg: 'image',
  webp: 'image',
  gif: 'image',
  bmp: 'image',
  ico: 'image',
  avif: 'image',
  svg: 'image',
  mp3: 'audio',
  wav: 'audio',
  flac: 'audio',
  m4a: 'audio',
  ogg: 'audio',
  aac: 'audio',
  opus: 'audio',
  mp4: 'video',
  mkv: 'video',
  mov: 'video',
  webm: 'video',
  avi: 'video',
  wmv: 'video',
  flv: 'video',
  m4v: 'video',
  zip: 'archive',
  rar: 'archive',
  '7z': 'archive',
  tar: 'archive',
  gz: 'archive',
  bz2: 'archive',
  xz: 'archive',
  tgz: 'archive',
  doc: 'word',
  docx: 'word',
  odt: 'word',
  rtf: 'word',
  xls: 'sheet',
  xlsx: 'sheet',
  csv: 'sheet',
  ods: 'sheet',
  ppt: 'slide',
  pptx: 'slide',
  odp: 'slide',
  txt: 'code',
  md: 'code',
  json: 'code',
  xml: 'code',
  yaml: 'code',
  yml: 'code',
  html: 'code',
  htm: 'code',
  css: 'code',
  js: 'code',
  ts: 'code',
  jsx: 'code',
  tsx: 'code',
  rs: 'code',
  kt: 'code',
  java: 'code',
  py: 'code',
  sql: 'code',
  log: 'code',
  ini: 'code',
  toml: 'code',
};

const MIME_TO_CATEGORY: Array<[string, FileCategory]> = [
  ['application/vnd.android.package-archive', 'apk'],
  ['application/x-msdownload', 'exe'],
  ['application/x-msi', 'exe'],
  ['application/pdf', 'pdf'],
  ['image/', 'image'],
  ['audio/', 'audio'],
  ['video/', 'video'],
  ['application/zip', 'archive'],
  ['application/x-zip', 'archive'],
  ['application/x-7z-compressed', 'archive'],
  ['application/vnd.rar', 'archive'],
  ['application/x-rar-compressed', 'archive'],
  ['application/gzip', 'archive'],
  ['application/x-tar', 'archive'],
  ['application/msword', 'word'],
  ['wordprocessingml', 'word'],
  ['application/vnd.ms-excel', 'sheet'],
  ['spreadsheetml', 'sheet'],
  ['text/csv', 'sheet'],
  ['application/vnd.ms-powerpoint', 'slide'],
  ['presentationml', 'slide'],
  ['application/json', 'code'],
  ['application/xml', 'code'],
  ['text/xml', 'code'],
  ['text/html', 'code'],
  ['text/markdown', 'code'],
  ['text/plain', 'code'],
];

/**
 * Safely classifies a downloaded file into a display icon category using
 * normalized filename extension first, then sanitized MIME type prefix.
 * Never loads remote resources or trusts arbitrary server strings.
 */
export function classifyFileType(fileName?: string, mimeType?: string): FileCategory {
  const safeName = (fileName || '').trim().replace(/^.*[\\/]/, '');
  const dot = safeName.lastIndexOf('.');
  if (dot > 0 && dot < safeName.length - 1) {
    const ext = safeName.slice(dot + 1).toLowerCase().replace(/[^a-z0-9]/g, '');
    if (ext && Object.prototype.hasOwnProperty.call(EXT_TO_CATEGORY, ext)) {
      return EXT_TO_CATEGORY[ext];
    }
  }
  const cleanMime = (mimeType || '').trim().split(';')[0].toLowerCase();
  if (cleanMime && cleanMime !== 'application/octet-stream') {
    for (const [prefix, category] of MIME_TO_CATEGORY) {
      if (prefix.endsWith('/') ? cleanMime.startsWith(prefix) : cleanMime.includes(prefix)) {
        return category;
      }
    }
  }
  return 'generic';
}

const BADGE_CLASSES: Record<FileCategory, string> = {
  apk: 'bg-emerald-500/15 text-emerald-500 dark:text-emerald-400 border-emerald-500/20',
  exe: 'bg-sky-500/15 text-sky-600 dark:text-sky-400 border-sky-500/20',
  pdf: 'bg-rose-500/15 text-rose-600 dark:text-rose-400 border-rose-500/20',
  image: 'bg-violet-500/15 text-violet-600 dark:text-violet-400 border-violet-500/20',
  audio: 'bg-amber-500/15 text-amber-600 dark:text-amber-400 border-amber-500/20',
  video: 'bg-indigo-500/15 text-indigo-600 dark:text-indigo-400 border-indigo-500/20',
  archive: 'bg-yellow-500/15 text-yellow-600 dark:text-yellow-400 border-yellow-500/20',
  word: 'bg-blue-500/15 text-blue-600 dark:text-blue-400 border-blue-500/20',
  sheet: 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400 border-emerald-500/20',
  slide: 'bg-orange-500/15 text-orange-600 dark:text-orange-400 border-orange-500/20',
  code: 'bg-teal-500/15 text-teal-600 dark:text-teal-400 border-teal-500/20',
  generic: 'bg-[var(--nv-hover)] text-[var(--nv-fg-muted)] border-[var(--nv-border-subtle)]',
};

const CATEGORY_LABELS: Record<FileCategory, string> = {
  apk: 'Android app',
  exe: 'Windows app',
  pdf: 'PDF document',
  image: 'Image file',
  audio: 'Audio file',
  video: 'Video file',
  archive: 'Archive file',
  word: 'Document',
  sheet: 'Spreadsheet',
  slide: 'Presentation',
  code: 'Text / code file',
  generic: 'File',
};

interface FileTypeIconProps {
  downloadId?: number;
  fileExists?: boolean;
  fileName?: string;
  mimeType?: string;
  size?: 'sm' | 'md';
  className?: string;
}

const nativeIconCache = new Map<number, string | null>();
const nativeIconInflight = new Map<number, Promise<string | null>>();

function loadNativeIcon(id: number): Promise<string | null> {
  if (nativeIconCache.has(id)) {
    return Promise.resolve(nativeIconCache.get(id) ?? null);
  }
  const existing = nativeIconInflight.get(id);
  if (existing) return existing;
  const req = nuvoraApi.getDownloadIconBlobUrl(id).then((url) => {
    nativeIconCache.set(id, url);
    nativeIconInflight.delete(id);
    return url;
  });
  nativeIconInflight.set(id, req);
  return req;
}

export const FileTypeIcon: React.FC<FileTypeIconProps> = ({
  downloadId,
  fileExists,
  fileName,
  mimeType,
  size = 'md',
  className = '',
}) => {
  const canTryNative = !isAndroid() && typeof downloadId === 'number' && downloadId > 0 && fileExists !== false;
  const [nativeUrl, setNativeUrl] = useState<string | null>(() =>
    canTryNative && downloadId ? nativeIconCache.get(downloadId) ?? null : null
  );

  useEffect(() => {
    if (!canTryNative || !downloadId) {
      setNativeUrl(null);
      return;
    }
    let active = true;
    void loadNativeIcon(downloadId).then((url) => {
      if (active) setNativeUrl(url);
    });
    return () => {
      active = false;
    };
  }, [canTryNative, downloadId]);

  const category = classifyFileType(fileName, mimeType);
  const box = size === 'sm' ? 'w-7 h-7 rounded-[7px]' : 'w-8 h-8 rounded-[8px]';
  const glyph = size === 'sm' ? 'w-3.5 h-3.5' : 'w-4 h-4';

  if (nativeUrl) {
    return (
      <span
        className={`${box} grid place-items-center shrink-0 overflow-hidden ${className}`}
        title={CATEGORY_LABELS[category]}
      >
        <img
          src={nativeUrl}
          alt=""
          draggable={false}
          onError={() => {
            if (downloadId) nativeIconCache.set(downloadId, null);
            setNativeUrl(null);
          }}
          className="w-full h-full object-contain rounded-[6px]"
        />
      </span>
    );
  }

  const renderGlyph = () => {
    switch (category) {
      case 'apk':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <path d="M5 12a7 7 0 0 1 14 0v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-5Z" />
            <path d="M8 5.5 6.5 3.5" />
            <path d="M16 5.5 17.5 3.5" />
            <circle cx="9.5" cy="11.5" r="0.8" fill="currentColor" stroke="none" />
            <circle cx="14.5" cy="11.5" r="0.8" fill="currentColor" stroke="none" />
          </svg>
        );
      case 'exe':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <rect x="3" y="4" width="18" height="16" rx="2" />
            <path d="M3 9h18" />
            <path d="M7 14h4" />
            <path d="M14 14h3" />
          </svg>
        );
      case 'pdf':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <polyline points="14 2 14 8 20 8" />
            <path d="M8 14h8" />
            <path d="M8 17.5h5" />
          </svg>
        );
      case 'image':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <rect x="3" y="3" width="18" height="18" rx="2.5" />
            <circle cx="8.5" cy="8.5" r="1.5" />
            <path d="m21 15-5-5L5 21" />
          </svg>
        );
      case 'audio':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <path d="M9 18V5l12-2v13" />
            <circle cx="6" cy="18" r="3" />
            <circle cx="18" cy="16" r="3" />
          </svg>
        );
      case 'video':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2" y="4" width="20" height="16" rx="2.5" />
            <polygon points="10 9 16 12 10 15 10 9" fill="currentColor" stroke="none" />
          </svg>
        );
      case 'archive':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <rect x="3" y="4" width="18" height="5" rx="1" />
            <path d="M5 9v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9" />
            <path d="M10 13h4" />
          </svg>
        );
      case 'word':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <polyline points="14 2 14 8 20 8" />
            <line x1="8" y1="13" x2="16" y2="13" />
            <line x1="8" y1="17" x2="13" y2="17" />
          </svg>
        );
      case 'sheet':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <rect x="3" y="3" width="18" height="18" rx="2" />
            <path d="M3 9h18M3 15h18M9 3v18" />
          </svg>
        );
      case 'slide':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2" y="3" width="20" height="14" rx="2" />
            <path d="M8 21h8M12 17v4" />
            <path d="m8 11 2.5-2.5L13 11l3-3" />
          </svg>
        );
      case 'code':
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <polyline points="16 18 22 12 16 6" />
            <polyline points="8 6 2 12 8 18" />
          </svg>
        );
      default:
        return (
          <svg className={glyph} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <polyline points="14 2 14 8 20 8" />
          </svg>
        );
    }
  };

  return (
    <span
      role="img"
      aria-label={CATEGORY_LABELS[category]}
      title={CATEGORY_LABELS[category]}
      className={`${box} border grid place-items-center shrink-0 ${BADGE_CLASSES[category]} ${className}`}
    >
      {renderGlyph()}
    </span>
  );
};
