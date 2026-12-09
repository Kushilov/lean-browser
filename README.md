# Lean Browser

A small personal browser for Windows. It uses the WebView2 engine that is already part of Windows, so the app itself is only a few megabytes.

## What it does

- Tabs in colour-coded groups. Click a group name to fold it; double-click or right-click it to rename.
- Bookmarks (the star), shown on the start page and in the side menu, with a search box. Import them from Chrome in one click, or from a bookmarks file exported by any browser.
- Bookmark sync built in (Bookmarks Merger): switch on **Keep bookmarks the same as Chrome, Edge and Brave** in Settings > Bookmark sync. Lean Browser starts the Bookmarks Merger service for you in the background (no window, nothing to find or double-click), joins the sync with no extension to install, and shows the sync dashboard as a tab (Settings > Open sync dashboard). The first time, click **Allow Lean Browser** in Settings. The service keeps running after Lean Browser closes, so Chrome, Edge and Brave stay in sync; stop it from the dashboard. Needs Python and the Bookmarks Merger folder on this computer (found automatically, or Settings > Choose folder).
- Light and dark: the sun or moon button in the top bar, or Settings > Appearance to match Windows.
- Offers to save passwords and form details when you sign in. WebView2 keeps them encrypted with your Windows account, like Edge does.
- Tabs you have not looked at for a few minutes go to sleep and use no memory. They wake when clicked.
- Hidden tabs are asked to hand memory back to Windows.
- Ads and trackers are blocked (Edge's strict tracker list plus a list of the main ad networks), and common ad slots, cookie banners and sign-up pop-ups are hidden.
- Zoom per site (the − / + buttons, or Ctrl and + / −, Ctrl and 0 to reset).
- Websites can be shown in Times New Roman (switch in Settings).
- Book reader: opens EPUB books in its own reader (chapters, page turning with the arrow keys, Narrow / Medium / Full width, text size, remembers your page) and PDF files in the built-in PDF viewer.
- A Claude tab: when "Let Claude use a tab" is on, Claude running on this computer can drive one tab while you work in the others.

## Install

1. Open the **Releases** page of this repository (right-hand side on GitHub).
2. Under the newest release, click the file ending in **setup.exe**.
3. Double-click the downloaded file. Windows may show "Windows protected your PC" because the app is not signed by a company. Click **More info**, then **Run anyway**.

## Where your data is kept

Bookmarks, groups and settings are stored in `%APPDATA%\uk.kushilov.leanbrowser`. Website data (sign-ins, cookies) is stored next to it by WebView2.

## The Claude tab

Switching on **Let Claude use a tab** makes the browser listen on `127.0.0.1:9222` (this computer only) using the Chrome DevTools Protocol. Any program on this computer can use that connection while it is on, so turn it off when you do not need it. Press the spark button in the top bar to open the Claude tab.
