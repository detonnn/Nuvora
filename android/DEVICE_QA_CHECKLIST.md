# Nuvora Mobile (Android) — Pre-Release Device QA Checklist

**Package:** `com.nuvora.browser`  
**Supported OS Range:** Android 8.0 Oreo (`API 26`) through Android 15 (`API 35`)  
**Target Build:** `v1.2.1` (`versionCode = 10201`)

> Scope: debug APK built from the uncommitted v1.2.1 working tree. This list is the required real-device gate before promoting to a release candidate.

---

## 1. Automated Verification vs. Physical Device Testing

### Covered by Automated Build & Unit Tests (Already Executed)
- **TypeScript & React Bundle Integrity:** `npx tsc -b --pretty false` and `npm run build` (`frontend/`).
- **Omnibox & URL Policy (`NuvoraCoreUnitTest`):** URL vs. search query detection, `nuvora://` & `brows://` internal routing, dangerous scheme blocking (`javascript:`, `vbscript:`, `file:`, `content:`, `data:`, `blob:`), `utm_*` & 21 click-tracker parameter stripping, HTTPS upgrade, and localhost/RFC1918 LAN exemptions.
- **Adblock Filter Engine (`NuvoraCoreUnitTest` + `AdblockEngineUnitTest`):** Shared `src/adblock/default_filters.txt` parsing, `$third-party` / type / `$domain=` scoping, exception rules (`@@`, `#@#`), wildcard/separator paths, YouTube playback/thumbnail preservation, malformed-rule skipping, and remote cache validation/sanitization.
- **Omnibox Suggestion Engine (`NuvoraCoreUnitTest`):** English & Indonesian Quick Actions, Popular Sites quick-match, Bookmark & History matching, Netscape `bookmarks.html` parsing, and download filename traversal sanitization.
- **Static Analysis & Packaging:** `./gradlew :app:lint`, `:app:assembleDebug`, `:app:assembleRelease` (R8 minification + resource shrinking), `aapt2 dump badging`, and `apksigner verify`.

### Requires Physical Android Hardware (Manual QA Below)
All items in Sections 2–12 below require interactive verification on real Android devices because JVM unit tests do not execute the OEM Chromium `Android System WebView` renderer, GPU video surfaces, soft keyboard (`InputMethodManager`), `RoleManager` system dialogs, or OS low-memory signals.

---

## 2. Device & OS Matrix

Install the debug APK via ADB before beginning:

```bash
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

- [ ] **Legacy OS Tier (Android 8.0 / 8.1 / 9.0 — API 26–28):**
  - Verify app launches cleanly, renders modern CSS (Tailwind 4) inside updated Android System WebView, uses 3-button navigation bar insets properly, falls back to `ACTION_MANAGE_DEFAULT_APPS_SETTINGS` for default browser selection, and prompts runtime `WRITE_EXTERNAL_STORAGE` **only** when starting a file download.
- [ ] **Mid OS Tier (Android 10 – Android 13 — API 29–33):**
  - Verify `RoleManager.ROLE_BROWSER` native default-browser sheet appears when tapping *Choose* / *Set as default*, and downloads save to `Downloads` without requesting storage permissions.
- [ ] **Current OS Tier (Android 14 / Android 15 — API 34–35):**
  - Verify edge-to-edge display cutout (punch-hole/notch) and gesture navigation pill insets never overlap the top Omnibox bar or the `56dp` bottom navigation bar.
- [ ] **Screen Size Matrix:**
  - **Compact screen (`320dp–360dp` width):** Bottom bar back/address/tabs/menu targets remain tappable (`44dp` hit targets) with no text clipping; New Tab 4-column shortcuts fit cleanly without horizontal overflow.
  - **Large screen (`412dp+` width / phablet):** Bottom bar and bottom menu sheet remain comfortably reachable one-handed; Tab Switcher switches cleanly from 2-column portrait cards to 3-column landscape cards.

---

## 3. First-Run Onboarding & Default Browser Registration
- [ ] Cold-launch after fresh install: **Welcome to Nuvora — Explore Beyond.** onboarding modal appears automatically.
- [ ] Tap **Choose** on *Set Nuvora as default browser*: system Default Browser dialog/settings opens (never silently modifies system defaults).
- [ ] Tap **Start Exploring**: onboarding dismisses; force-stop and relaunch app to confirm `onboarding_completed` persisted in SQLite and onboarding does not reappear.
- [ ] Tap an `https://` link in an external app (e.g., Notes/Messages) when Nuvora is default browser: Nuvora opens the link in a tab immediately (both from cold start and while already running in background).

---

## 4. Touch Gestures, Scrolling & Context Menus
- [ ] Navigate to a long article (e.g., `https://en.wikipedia.org/wiki/Rust_(programming_language)`): vertical fling scrolling is smooth at native display refresh rate with zero touch delay or accidental bottom-bar interception.
- [ ] Pinch-to-zoom in and out on a desktop-layout table or diagram: zoom works smoothly without displaying legacy `+ / -` overlay buttons.
- [ ] Long-press an `<a href="https://...">` hyperlink: native context dialog appears with *Open in new tab*, *Open in private tab*, *Copy link address*, *Share link*, and *Download link*.
- [ ] Long-press an `<img>` element: context dialog offers *Copy image URL*, *Share link*, and *Download image*.

---

## 5. Omnibox, Keyboard Focus & Website Forms
- [ ] From an external web page, tap the bottom address pill once: Omnibox sheet opens, pre-fills and selects the current URL, and **immediately raises the Android soft keyboard on the first tap**.
- [ ] Type `pengaturan` or `history`: Quick Action badge appears; tapping opens the corresponding internal view and dismisses the keyboard.
- [ ] Switch search engine pills (`Google` → `DuckDuckGo` → `Brave` → `Bing`) inside the Omnibox header and submit a search query (`enterKeyHint="go"`): search executes on the selected engine and persists across restarts.
- [ ] Tap a text `<input>` or `<textarea>` inside an external website (e.g., `https://duckduckgo.com` or GitHub sign-in):
  - Soft keyboard opens, Nuvora's `56dp` bottom bar hides automatically while typing into the website form so the input field has maximum vertical viewport (verify in **both portrait and landscape**), and the `56dp` bottom bar reappears as soon as the keyboard closes.

---

## 6. Multi-Tab Browsing & Animations
- [ ] Tap the `[ 1 ]` tab counter pill in the bottom bar: Mobile Card Tab Switcher opens showing active tab badge, favicon, title, and hostname.
- [ ] Open 4 normal tabs across different domains and switch between them: active page swaps immediately; scroll position in recently used tabs is preserved.
- [ ] Tap `×` on an open tab card: card plays the smooth `145ms` scale/fade close animation before removal; closing the last remaining tab opens a fresh `New Tab` automatically.
- [ ] Verify Android Back navigation order:
  1. Exits HTML5 fullscreen video if active.
  2. Dismisses open UI sheets (Omnibox, Tab Switcher, Menu) if open.
  3. Navigates backward in active `WebView` history if `canGoBack` is true.
  4. Returns from internal sub-pages (`Settings`, `History`, `Bookmarks`, `Downloads`) to `New Tab`.
  5. Exits the activity cleanly when on `New Tab` with no back history.

---

## 7. Private Browsing, Security & Shields
- [ ] Open Tab Switcher → **Private** segment → **New Private Tab**: bottom bar and Omnibox display violet Private accent.
- [ ] Type 3+ characters in Omnibox while in a Private tab: verify **no** live remote search autocomplete network requests are sent (`Private tab active` banner shown).
- [ ] Browse 2 websites in Private tabs, then open `nuvora://history`: verify **zero** Private URLs appear in browsing history.
- [ ] Force-close and reopen Nuvora with `On startup: Continue where you left off`: verify normal tabs restore while Private tabs are **never** restored after cold process death.
- [ ] Navigate to `https://expired.badssl.com/` or `https://self-signed.badssl.com/`: verify connection is **blocked** (`Blocked insecure connection (invalid SSL certificate)`) and never bypassed.
- [ ] Tap a `mailto:test@example.com` or `tel:+123456789` link: verify confirmation dialog (*Open external application?*) appears before launching any external app.
- [ ] Navigate to a URL with tracking parameters (`https://example.com/?utm_source=test&fbclid=123&keep=1`): verify address bar loads `https://example.com/?keep=1` and Shields counter increments.
- [ ] Toggle **Nuvora Shields** off and back on from the `⋮` Menu bottom sheet: verify cosmetic ad styles are removed when off and re-applied when on.

---

## 8. Bookmarks & History Persistence
- [ ] Open `⋮` Menu → **Bookmark** (star icon) on an external site, then open `nuvora://bookmarks`: bookmark is listed.
- [ ] Tap the **Edit** (pencil) button on a bookmark, modify its Title and URL, and tap **Save**: changes persist after force-stopping and reopening the app.
- [ ] Import a `.html` Netscape bookmarks export via **Settings → Import data...**: bookmarks import cleanly via Android's native file picker.
- [ ] Open `nuvora://history`, type a keyword into *Search visited pages...*, delete a single item (`×`), and test **Clear all history**.

---

## 9. Downloads
- [ ] Trigger a direct HTTPS file download (e.g., a sample PDF or ZIP file) or enter a direct file URL in `nuvora://downloads`:
  - Toast confirms `Downloading <filename>`.
  - `nuvora://downloads` displays live percentage progress bar while running, then transitions to `completed` with toast `Download complete: <filename>`.
  - Verify the downloaded file opens from Android's system **Files / Downloads** app.
- [ ] Test an invalid/unreachable file URL: verify status updates to `failed` with a human-readable error reason.

---

## 10. Fullscreen HTML5 Video & Rotation
- [ ] Open an HTML5 video (e.g., `https://m.youtube.com`) and tap the video player's **Fullscreen** button:
  - Video enters immersive fullscreen, system status/navigation bars hide, orientation switches smoothly to sensor-landscape, and the screen stays awake (`keepScreenOn`) during playback.
- [ ] Press Android Back (or the video player's exit-fullscreen button):
  - Exits fullscreen cleanly without reloading or pausing the video, restores portrait/unspecified orientation, and restores Nuvora's bottom navigation bar.
- [ ] Rotate the phone Portrait → Landscape → Portrait on a standard web page and on `New Tab`:
  - WebView does **not** reload or lose scroll position; status bar, cutout, and navigation bar insets adjust cleanly.

---

## 11. Backgrounding, Process Recreation & Low-Memory Resilience
- [ ] Open **10+ tabs** with real websites:
  - Verify app remains smooth (engine keeps at most 5 live `WebView` instances in memory and hibernates older background tabs via saved state bundles).
  - Switch back to Tab #1 (hibernated): verify it restores seamlessly on activation without crashing.
- [ ] Background Nuvora (press Home) with 10+ tabs open: verify **no** `TransactionTooLargeException` crash occurs (`onSaveInstanceState` bounds serialized WebView state).
- [ ] Simulate severe OS memory pressure via ADB while Nuvora is running:
  ```bash
  adb shell am send-trim-memory com.nuvora.browser RUNNING_CRITICAL
  ```
  Verify active tab remains responsive and switching to an evicted background tab reloads it cleanly.
- [ ] Enable Android Developer Options → **Don't keep activities**, browse a site, press Home, and reopen Nuvora from Recents: verify active tab and open non-private tab list restore cleanly.

---

## 12. Adblock Filter Cache, Background Refresh & Network Failure

Run these checks with the debug APK (`adb shell run-as com.nuvora.browser ...` works on debug builds only).

- [ ] **Cold start in airplane mode / no network:** launch Nuvora with Wi-Fi and mobile data off; browsing, Shields counter, and bundled cosmetic filtering still work and the app never shows a crash or ANR.
- [ ] **Successful remote refresh (network on):** launch with network, wait up to ~30 seconds, then check the cache exists and is non-empty:
  ```bash
  adb shell run-as com.nuvora.browser ls -l files/filters
  ```
  Verify `remote_filters.txt` exists, is ≤ 2 MB, and the app remains responsive while it downloads.
- [ ] **Network failure keeps last good cache:** with a valid cache present, re-launch offline; verify the cache file is unchanged and Shields still blocks known ad domains (e.g. `https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js` shows as blocked in the Shields counter).
- [ ] **Corrupt cache self-heals:** corrupt the cache (`adb shell run-as com.nuvora.browser sh -c 'echo garbage > files/filters/remote_filters.txt'`), relaunch online, and verify the browser still starts (bundled rules only) and replaces the corrupt file after refresh. Relaunch offline after corrupting to confirm bundled fallback works with no crash.
- [ ] **Shields toggle + engine refresh:** toggle **Nuvora Shields** off/on on an already-open page and verify cosmetic ad slots are removed/re-shown without reloading the page.
- [ ] **Rotation / back during refresh:** exit or rotate the activity while the refresh is running; verify no ANR, no crash, and the next launch is still responsive.
