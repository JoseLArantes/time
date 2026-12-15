# Seed Catalog v1 — Canonical Apps, Domain Rules, and Heuristics

Structured as recommended: **one canonical catalog** (not three lists), **two tiers**, **domain rules** for the in-browser half of time, **heuristic rules** for the traps, and an **identity-key strategy**. Platform markers: `✓` = native/head-tier, `—` = negligible or browser-only.

---

## 1. Category taxonomy + default weights

Weights are seeds for productivity scoring; every one is user-overridable. `0` = context-dependent (URL/title/child-process decides).

| Category | Weight | Rationale |
|---|---|---|
| Software Development | +2 | Core for technical users |
| Design & Graphics | +2 | Core for creative users |
| Video & Audio Production | +2 | Core for media users |
| Documents & Office | +1 | General knowledge work |
| Notes & Knowledge | +1 | Writing, research, reference |
| Tasks & Planning | +1 | Organization |
| Email & Calendar | 0 | Work or noise |
| Communication & Chat | 0 | Work or social |
| Meetings & Calls | 0 | Collaboration or waste |
| AI & Assistants | +1 | Often work, often rabbit-hole |
| Browsers & Web | 0 | **URL rules decide** |
| System & Utilities | 0 | Maintenance, not output |
| Media & Entertainment | −1 | Leisure |
| Games | −2 | Leisure |
| Social & Community | −2 | Leisure / distraction |
| *Uncategorized* | 0 | Fallback; never score, always surface for review |

---

## 2. Tier 1 — Canonical head catalog (~100 apps)

The launch seed. Grouped by category; platform columns are the identity-map targets.

### Browsers & Web
| App | mac | win | lin |
|---|---|---|---|
| Safari | ✓ | — | — |
| Google Chrome | ✓ | ✓ | ✓ |
| Microsoft Edge | ✓ | ✓ | ✓ |
| Firefox | ✓ | ✓ | ✓ |
| Brave | ✓ | ✓ | ✓ |
| Chromium | — | ✓ | ✓ |
| Dia | ✓ | ✓ | — |

### Email & Calendar
| App | mac | win | lin |
|---|---|---|---|
| Apple Mail | ✓ | — | — |
| Apple Calendar | ✓ | — | — |
| Microsoft Outlook | ✓ | ✓ | — |
| Thunderbird | ✓ | ✓ | ✓ |
| Evolution | — | — | ✓ |

### Communication & Chat
| App | mac | win | lin |
|---|---|---|---|
| Messages | ✓ | — | — |
| Slack | ✓ | ✓ | ✓ |
| Microsoft Teams | ✓ | ✓ | ✓ |
| Discord | ✓ | ✓ | ✓ |
| WhatsApp | ✓ | ✓ | ✓ |
| Telegram | ✓ | ✓ | ✓ |
| Signal | ✓ | ✓ | ✓ |

### Meetings & Calls
| App | mac | win | lin |
|---|---|---|---|
| Zoom | ✓ | ✓ | ✓ |
| FaceTime | ✓ | — | — |

### Documents & Office
| App | mac | win | lin |
|---|---|---|---|
| Microsoft Word | ✓ | ✓ | — |
| Microsoft Excel | ✓ | ✓ | — |
| Microsoft PowerPoint | ✓ | ✓ | — |
| Pages | ✓ | — | — |
| Numbers | ✓ | — | — |
| Keynote | ✓ | — | — |
| Preview | ✓ | — | — |
| LibreOffice | ✓ | ✓ | ✓ |
| Notepad | — | ✓ | — |
| Kate / gedit / GNOME Text Editor | — | — | ✓ |

### Notes & Knowledge
| App | mac | win | lin |
|---|---|---|---|
| Apple Notes | ✓ | — | — |
| Notion | ✓ | ✓ | ✓ |
| Obsidian | ✓ | ✓ | ✓ |
| OneNote | ✓ | ✓ | — |
| Joplin | ✓ | ✓ | ✓ |

### Tasks & Planning
| App | mac | win | lin |
|---|---|---|---|
| Reminders | ✓ | — | — |
| Things 3 | ✓ | — | — |
| Microsoft To Do | ✓ | ✓ | — |
| Todoist | ✓ | ✓ | ✓ |

### Software Development
| App | mac | win | lin |
|---|---|---|---|
| Visual Studio Code | ✓ | ✓ | ✓ |
| VSCodium | ✓ | ✓ | ✓ |
| Cursor | ✓ | ✓ | ✓ |
| Xcode | ✓ | — | — |
| Visual Studio | — | ✓ | — |
| IntelliJ IDEA | ✓ | ✓ | ✓ |
| WebStorm | ✓ | ✓ | ✓ |
| PyCharm | ✓ | ✓ | ✓ |
| Neovim / Vim | ✓ | ✓ | ✓ |
| Emacs | ✓ | ✓ | ✓ |
| Terminal (macOS) | ✓ | — | — |
| iTerm2 | ✓ | — | — |
| Windows Terminal | — | ✓ | — |
| PowerShell | — | ✓ | — |
| GNOME Terminal | — | — | ✓ |
| Konsole | — | — | ✓ |
| Kitty | ✓ | — | ✓ |
| Alacritty | ✓ | ✓ | ✓ |
| Docker Desktop | ✓ | ✓ | ✓ |
| Postman | ✓ | ✓ | ✓ |
| DBeaver | ✓ | ✓ | ✓ |

### Design & Graphics
| App | mac | win | lin |
|---|---|---|---|
| Figma | ✓ | ✓ | — |
| Sketch | ✓ | — | — |
| Adobe Photoshop | ✓ | ✓ | — |
| Adobe Illustrator | ✓ | ✓ | — |
| Blender | ✓ | ✓ | ✓ |
| GIMP | ✓ | ✓ | ✓ |
| Inkscape | ✓ | ✓ | ✓ |
| Krita | ✓ | ✓ | ✓ |

### Video & Audio Production
| App | mac | win | lin |
|---|---|---|---|
| Final Cut Pro | ✓ | — | — |
| Adobe Premiere Pro | ✓ | ✓ | — |
| DaVinci Resolve | ✓ | ✓ | ✓ |
| OBS Studio | ✓ | ✓ | ✓ |
| Audacity | ✓ | ✓ | ✓ |

### Media & Entertainment
| App | mac | win | lin |
|---|---|---|---|
| Spotify | ✓ | ✓ | ✓ |
| Apple Music | ✓ | ✓ | — |
| QuickTime Player | ✓ | — | — |
| IINA | ✓ | — | — |
| VLC | ✓ | ✓ | ✓ |
| mpv | ✓ | ✓ | ✓ |

### Games
| App | mac | win | lin |
|---|---|---|---|
| Steam | ✓ | ✓ | ✓ |
| Xbox | — | ✓ | — |

### System & Utilities
| App | mac | win | lin |
|---|---|---|---|
| Finder | ✓ | — | — |
| System Settings (macOS) | ✓ | — | — |
| File Explorer | — | ✓ | — |
| Task Manager | — | ✓ | — |
| Settings (Windows) | — | ✓ | — |
| PowerToys | — | ✓ | — |
| Nautilus (Files) | — | — | ✓ |
| Dolphin | — | — | ✓ |
| Thunar | — | — | ✓ |
| GNOME Settings | — | — | ✓ |
| KDE System Settings | — | — | ✓ |
| System Monitor / btop / htop | — | — | ✓ |
| Raycast | ✓ | — | — |
| KeePassXC | ✓ | ✓ | ✓ |
| 1Password | ✓ | ✓ | ✓ |

### AI & Assistants
| App | mac | win | lin |
|---|---|---|---|
| ChatGPT | ✓ | ✓ | — |
| Claude | ✓ | ✓ | — |
| Copilot | — | ✓ | — |
| LM Studio | ✓ | ✓ | ✓ |

---

## 3. Tier 2 — Extension pack (~60 apps)

Add after Tier 1 is stable. Same categories; listed compactly.

- **Browsers:** Vivaldi, Opera, Zen, Tor Browser, *Arc (⚠ sunset 2026-12-22 — keep only for historical data)*
- **Email:** Fantastical, Spark, Mailspring, Geary
- **Chat:** Element, Mattermost, Skype, Zulip
- **Meetings:** Webex
- **Office:** OnlyOffice, WPS Office, Acrobat Reader, PDF Expert
- **Notes:** Logseq, Evernote, Bear, Craft, Standard Notes, Anytype, Zotero, Calibre
- **Tasks:** TickTick, OmniFocus, Linear, Trello, Asana
- **Dev:** Zed, Sublime Text, Rider, GoLand, WezTerm, Ghostty, Warp, tmux, Podman, Insomnia, Bruno, MySQL Workbench, TablePlus, pgAdmin, MongoDB Compass, GitHub Desktop, GitKraken, Sublime Merge, Android Studio, Godot, Unity
- **Design:** InDesign, Lightroom, Affinity Designer, Affinity Photo, Affinity Publisher, Canva, Framer, Spline, AutoCAD, Fusion 360, FreeCAD, KiCad, darktable, Miro
- **Video/Audio:** Logic Pro, GarageBand, After Effects, Audition, Kdenlive, Shotcut, Ableton Live, FL Studio, Reaper, HandBrake, Streamlabs
- **Media:** Apple TV, Podcasts, Windows Media Player, Rhythmbox, Elisa, Plex
- **Games:** Epic Games Launcher, Battle.net, GOG Galaxy, EA App, Lutris, Heroic, Bottles, Minecraft Launcher
- **System:** Activity Monitor, Everything, 7-Zip, WinRAR, Nemo, GNOME Software, KDE Discover, Alfred, Rectangle, Magnet, CleanShot X, Shottr, Bitwarden, Google Drive, OneDrive, Nextcloud, Syncthing, Parallels, UTM, VirtualBox, VMware, AnyDesk, RustDesk, TeamViewer, Microsoft Remote Desktop, Flameshot, Spectacle
- **AI:** Ollama, Jan, Perplexity

---

## 4. Domain / URL rules (~48)

The highest-leverage list. Roughly half of desktop time is in-browser; app seeding alone caps there. Match on registrable domain + path prefix; specificity-ordered.

| Domain pattern | Category | Note |
|---|---|---|
| `mail.google.com` | Email & Calendar | Gmail |
| `calendar.google.com` | Email & Calendar | |
| `outlook.office.com`, `outlook.live.com` | Email & Calendar | Outlook Web |
| `docs.google.com` | Documents & Office | Docs/Sheets/Slides |
| `office.com`, `*.officeapps.live.com` | Documents & Office | Office Web |
| `onedrive.live.com` | System & Utilities | |
| `github.com` | Software Development | |
| `gitlab.com`, `bitbucket.org` | Software Development | |
| `stackoverflow.com`, `*.stackexchange.com` | Software Development | |
| `developer.mozilla.org` | Software Development | MDN |
| `npmjs.com`, `pypi.org`, `hub.docker.com` | Software Development | Registries |
| `console.aws.amazon.com` | Software Development | |
| `portal.azure.com` | Software Development | |
| `console.cloud.google.com` | Software Development | |
| `grafana.*`, `:3000` | Software Development | Observability |
| `kibana.*`, `:5601` | Software Development | |
| `:9090` | Software Development | Prometheus |
| `phpmyadmin.*`, `adminer.*` | Software Development | DB admin |
| `localhost`, `127.0.0.1`, `*.local`, `:5173`, `:8080` | Software Development | Dev servers |
| `stackblitz.com`, `codesandbox.io`, `replit.com` | Software Development | Cloud IDEs |
| `vercel.com`, `netlify.com`, `dash.cloudflare.com` | Software Development | Deploy/infra |
| `app.datadoghq.com`, `one.newrelic.com`, `sentry.io` | Software Development | Observability |
| `*.atlassian.net/jira`, `jira.*` | Tasks & Planning | |
| `*.atlassian.net/wiki`, `confluence.*` | Notes & Knowledge | |
| `linear.app` | Tasks & Planning | |
| `notion.so` | Notes & Knowledge | |
| `trello.com`, `app.asana.com` | Tasks & Planning | |
| `miro.com` | Design & Graphics | |
| `figma.com` | Design & Graphics | Figma + FigJam |
| `canva.com`, `penpot.app` | Design & Graphics | |
| `youtube.com` | Media & Entertainment | |
| `netflix.com`, `twitch.tv` | Media & Entertainment | |
| `open.spotify.com` | Media & Entertainment | |
| `x.com`, `twitter.com` | Social & Community | |
| `reddit.com` | Social & Community | |
| `linkedin.com` | Social & Community | Professional-social |
| `facebook.com`, `instagram.com` | Social & Community | |
| `mastodon.*`, `fosstodon.org` | Social & Community | |
| `news.ycombinator.com` | Social & Community | |
| `chatgpt.com`, `chat.openai.com` | AI & Assistants | |
| `claude.ai` | AI & Assistants | |
| `gemini.google.com` | AI & Assistants | |
| `perplexity.ai` | AI & Assistants | |
| `copilot.microsoft.com` | AI & Assistants | |
| `app.slack.com`, `discord.com` | Communication & Chat | Web clients |
| `web.whatsapp.com`, `web.telegram.org` | Communication & Chat | |
| `teams.microsoft.com`, `meet.google.com`, `app.zoom.us` | Meetings & Calls | |
| `wikipedia.org` | Notes & Knowledge | Reference |

---

## 5. Heuristic / trap rules

These resolve what app-identity alone cannot. Order matters: specific > general.

| # | Rule | Resolution |
|---|---|---|
| 1 | **Browser is a container** | App = Browsers & Web (weight 0); URL rules override. No URL → keep neutral, surface for review. |
| 2 | **Terminal is a container** | Default Software Development; refine via title / cwd / child-process. `tmux`/`screen` hide the real activity — title parsing or shell hooks needed. |
| 3 | **CLI AI agents run inside terminals** | Claude Code, Codex CLI, Gemini CLI → AI & Assistants (or Software Development) via process/title match, not a windowed app. |
| 4 | **Games foreground the game exe, not the launcher** | Steam/Xbox = Games; add a path rule for Steam library dirs (`steamapps/common/*`) so played games don't land in Uncategorized. |
| 5 | **Windows Store/UWP apps foreground `ApplicationFrameHost.exe`** | Resolve the hosted child (`CoreWindow`) + AppUserModelID; never categorize AFH itself. |
| 6 | **Electron apps share Chromium internals** | Identity = bundle ID / exe + product name, not "Chrome" or "Electron". |
| 7 | **PWAs masquerade as browser windows** | AppUserModelID (Win) / bundle ID (mac) / `.desktop` ID (lin) separates PWA from browser. |
| 8 | **Remote desktop / VM windows** | AnyDesk/RustDesk/TeamViewer/RDP/Parallels/UTM/VirtualBox = System & Utilities; the *real* work happens on the remote/guest — local sensing sees only the client. |
| 9 | **Meeting detection** | Zoom/Teams/FaceTime + mic/camera-in-use or calendar overlap → Meetings & Calls, even if another app is foreground. |
| 10 | **Idle vs. passive attention** | Media playback / fullscreen video / scroll activity → don't mark AFK during reading/watching; input-idle alone undercounts. |
| 11 | **Context-dependent chat** | Discord/Telegram/Slack = Communication (0); user/workspace overrides decide work vs. social. |
| 12 | **Sensitive apps** | Password managers, banking, health → System & Utilities or a private category; redact titles by default. |

---

## 6. Identity-key strategy + representative examples

**The catalog keys on identity, not display name.** One canonical row → three platform keys. Keys vary by version/packaging, so treat these as *representative — verify against installed builds*.

| Canonical app | macOS bundle ID | Windows exe / AUMID | Linux WM_CLASS / .desktop |
|---|---|---|---|
| Safari | `com.apple.Safari` | — | — |
| Chrome | `com.google.Chrome` | `chrome.exe` | `google-chrome` / `google-chrome.desktop` |
| Firefox | `org.mozilla.firefox` | `firefox.exe` | `firefox` / `org.mozilla.firefox.desktop` |
| VS Code | `com.microsoft.VSCode` | `Code.exe` | `code` / `code.desktop` |
| Xcode | `com.apple.dt.Xcode` | — | — |
| Terminal (macOS) | `com.apple.Terminal` | — | — |
| iTerm2 | `com.googlecode.iterm2` | — | — |
| Slack | `com.tinyspeck.slackmacgap` | `slack.exe` | `slack` / `slack.desktop` |
| Zoom | `us.zoom.xos` | `Zoom.exe` | `zoom` / `zoom.desktop` |
| Obsidian | `md.obsidian` | `Obsidian.exe` | `obsidian` / `md.obsidian.desktop` |
| Spotify | `com.spotify.client` | `Spotify.exe` | `spotify` / `spotify.desktop` |
| Finder | `com.apple.finder` | — | — |
| Apple Mail | `com.apple.mail` | — | — |
| Word | `com.microsoft.Word` | `WINWORD.EXE` | — |
| Excel | `com.microsoft.Excel` | `EXCEL.EXE` | — |
| Figma | `com.figma.Desktop` | `Figma.exe` | — |
| Sketch | `com.bohemiancoding.sketch3` | — | — |
| Things 3 | `com.culturedcode.ThingsMac` | — | — |
| Raycast | `com.raycast.macos` | — | — |
| Docker Desktop | `com.docker.docker` | `Docker Desktop.exe` | `docker-desktop` / `docker-desktop.desktop` |
| File Explorer | — | `explorer.exe` | — |
| Notepad++ | — | `notepad++.exe` | — |
| Windows Terminal | — | `WindowsTerminal.exe` | — |
| PowerShell | — | `pwsh.exe` (7) / `powershell.exe` (5) | — |
| Visual Studio | — | `devenv.exe` | — |
| GNOME Terminal | — | — | `gnome-terminal-server` / `org.gnome.Terminal.desktop` |
| Nautilus | — | — | `org.gnome.Nautilus` / `org.gnome.Nautilus.desktop` |
| Dolphin | — | — | `dolphin` / `org.kde.dolphin.desktop` |
| GIMP | — | — | `gimp` / `org.gimp.GIMP.desktop` |
| VLC | — | — | `vlc` / `org.videolan.VLC.desktop` |

**Matching hierarchy per platform:**
- **macOS:** bundle ID (primary) → executable path → localized name (fallback).
- **Windows:** exe path + version-resource ProductName + AppUserModelID (UWP/PWA) → signer. Never PID alone (recycles).
- **Linux:** `.desktop` ID / cgroup app-scope (Wayland) → `WM_CLASS` + `StartupWMClass` (X11) → `/proc/exe`. `WM_CLASS` is client-declared and untrusted; Flatpak/Snap PID namespaces break naive `/proc` joins.

---

## 7. Learning loop & catalog maintenance

- **Every user recategorization becomes a rule** (app-level, then title/URL-level). Corrections are the cheapest catalog growth.
- **Opt-in unknown-app telemetry:** report identity key + category suggestion, never titles. Grows the canonical catalog without privacy cost.
- **Ship catalog updates independently of app releases.** The Arc sunset is the canonical example: a head-tier browser dies on a known date; the catalog needs an owner and a deprecation flag, not just authorship.
- **Deprecation flags:** mark dying apps (Arc, Adobe XD, Skype) so historical data stays categorized but new seeds don't promote them.
- **Persona packs:** the base seed is general; optional packs (DevOps, Design, Media, Gaming) reorder weights and promote relevant Tier 2 apps. This is how you serve the union of personas without bloating the default.
- **Optional categories not seeded by default:** Shopping, Finance, Personal, Health — add if the product serves life-tracking, not just work.