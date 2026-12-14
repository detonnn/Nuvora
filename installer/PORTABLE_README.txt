========================================================================
Nuvora v{{VERSION}} (Portable x64 for Windows)
Explore Beyond.
========================================================================

Thank you for downloading Nuvora!

1. HOW TO LAUNCH NUVORA
-----------------------
1. Extract ALL files from this ZIP archive into a normal Windows folder
   (for example: C:\Apps\Nuvora or %USERPROFILE%\Desktop\Nuvora).
   Do not run Nuvora directly from inside the unextracted ZIP preview.
2. Double-click `Nuvora.exe` to start browsing.

2. PREREQUISITES
----------------
- Operating System: Windows 10 or Windows 11 (64-bit / x64)
- Runtime: Microsoft Edge WebView2 Evergreen Runtime
  (Pre-installed by default on Windows 11 and up-to-date Windows 10 systems.)

3. CHECKING WEBVIEW2 RUNTIME AVAILABILITY
-----------------------------------------
- Nuvora automatically verifies WebView2 Runtime availability on launch.
- You can also double-click `Check-WebView2.cmd` (or run
  `Nuvora.exe --check-webview2` in a terminal) to check the installed
  WebView2 Runtime version at any time.
- If WebView2 Runtime is missing, download Microsoft's official Evergreen
  Bootstrapper from:
  https://developer.microsoft.com/microsoft-edge/webview2/
  (Direct Microsoft permalink: https://go.microsoft.com/fwlink/p/?LinkId=2124703)

4. USER DATA & PERSISTENCE
--------------------------
- By default, bookmarks, browsing history, settings, adblock filter caches,
  and WebView2 profile data are stored safely in:
  %LOCALAPPDATA%\Nuvora
- Replacing or updating the portable folder with a newer Nuvora release
  preserves your existing browser data automatically.
- Advanced: To store profile data in a custom folder (such as a USB drive
  subfolder), set the `NUVORA_DATA_DIR` environment variable before launching
  `Nuvora.exe`.

5. SOURCE & RELEASES
--------------------
GitHub Repository: https://github.com/detonnn/Nuvora
Latest Releases:   https://github.com/detonnn/Nuvora/releases
License:           MIT License (see LICENSE)
