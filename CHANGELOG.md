# Changelog

Notable changes to DevNotes, newest first.

**The newest section is generated.** `.github/workflows/release.yml` writes it from the pull
requests merged since the last tag, then commits it **before** creating the tag — this file is
shipped inside the binary (`crates/engine/src/changelog.rs` embeds it with `include_str!`) and read
by "About → What's new", so a release whose section came after the tag would ship a binary
missing its own entry. Sections already written are never touched: edit them by hand freely.

Keep the shape — a `## ` heading per release, `### ` headings for the categories, one `- `
bullet per entry — or the entry will not be rendered. It is deliberately untranslated, like
the release notes the updater hands over.

## [1.4.0] - 2026-12-09

### 🐛 Fixed

- Dessin: the card's preview follows the light theme (#1937)
- Note editor: every tool is in reach in the side panel (#1936)
- Note editor: the toolbar wraps instead of being cut in the panel (#1935)

## [1.3.3] - 2026-12-09

### 🔧 Changed

- Logs: debug when developing, info in release, warnings in the file (#1900)

### 📖 Documentation

- Architecture: the wiki checked against the code, regrouped by area (#1911)
- Architecture: the reference split into a wiki of pages by area (#1898)

### 🧰 Under the hood

- Logs: each action says which note or card it acts on
- Logs: a line the core writes says which action it was written for
- serde_json 1.0.157: three security advisories fixed
- Logs: each write to requests and environments says what it changed (#1927)
- Logs: each write to notes, folders and spaces says what it changed (#1926)
- Logs: typed text shown in full in a development build's terminal (#1925)
- Logs: a test fails when typed text reaches a log line (#1918)
- App name: the documentation and the website read from the values (#1917)
- App name: packages and CI named from the values (#1908)
- Packages: the launch check lets the release's log lines through (#1921)
- App name: internal names neutral, literal ones held by a test (#1907)
- App name: the names in the code and on the disk read from the values (#1905)
- App name: the six names written once, read by one crate (#1904)
- Logs: the lines before a warning or a crash kept in the log file (#1903)
- Logs: each call to the core logged with its duration and outcome (#1902)
- Logs: each action of the person logged by name, in one place (#1901)
- E2E: a field is clicked again until it holds the keyboard (#1912)

### 📦 Dependencies

- Bump dirs from 6.0.0 to 7.0.0 (#1440)
- Bump the network group across 1 directory with 3 updates (#1929)
- Bump skrifa from 0.44.0 to 0.50.0 (#1439)
- Bump the rust-other group across 1 directory with 12 updates (#1933)
- Bump uuid from 11.1.1 to 14.0.3 in /crates/engine/sandbox (#1521)
- Bump string_decoder from 1.3.0 to 1.4.0 in /crates/engine/sandbox in the script-libraries group across 1 directory (#1686)
- Bump vitest from 4.1.12 to 5.1.2 in /website (#1646)
- Bump jsdom from 30.1.3 to 31.0.1 in /website (#1643)
- Bump cross-spawn from 7.0.6 to 7.1.2 in /website (#1711)
- Bump the website group across 1 directory with 14 updates (#1689)
- Bump yaml-rust2 from 0.13.0 to 0.13.2 in the serialisation group across 1 directory (#1641)
- Bump the crypto group across 1 directory with 2 updates (#1870)
- Bump the actions group across 1 directory with 4 updates (#1928)

## [1.3.2] - 2026-12-05

### 🐛 Fixed

- Notes header: holds still at every window width (#1882)
- Environments: variables just typed are kept when another is made (#1877)
- HTTP body: the file's line stands right under the kinds of body (#1875)
- Board: Align keeps a zone moved just before (#1868)
- Palette: Ctrl+C copies the note in hand (#1866)

### 🧰 Under the hood

- E2E: the gate is filled once the version is offered (#1920)
- macOS checks: off main, they run without blocking a merge (#1916)
- E2E: a toast is held by the pointer before its cross is clicked (#1910)
- E2E: the flavour looks for no glyph among the system's fonts (#1906)
- E2E: the gate's button is clicked again while nothing answers (#1899)
- E2E: a tool's answer is copied again until the clipboard holds it (#1897)
- E2E: a click is never lost to a slow frame or the system's pointer (#1895)
- Shortcuts: clippy passes with every feature on Windows and macOS (#1894)
- Menus: options are addressed by their value, not their position (#1891)
- E2E: journeys check the screen with one generic expect (#1890)
- E2E: SDK reads wait and every second click is checked (#1889)
- E2E: a journey checks nothing written is readable on the disk (#1888)
- E2E: library journeys, and the last scenarios and their driver removed (#1879)
- E2E: API, script and collection-run journeys replace their scenarios (#1878)
- E2E: journey of the tools, their catalogue walked as one table (#1873)
- E2E: journey of reaching DevNotes from outside its window (#1869)
- E2E: search, filter, space, folder and board journeys (#1864)
- E2E: Note, todo list, calculation and drawing journey (#1863)
- E2E: snippet and note-life journeys replace their scenarios (#1862)
- E2E: first-day and preferences journeys replace their scenarios (#1861)
- E2E: an SDK of the user's actions to write journeys (#1860)

## [1.3.1] - 2026-12-04

### 🐛 Fixed

- Application: the notes index is wiped from memory on exit (#1855)
- HTTP: an inherited auth set to None says so (#1828)
- Notes: a drag selects from where it was pressed (#1826)
- Calc: an error that starts with a unit keeps its case (#1840)
- Editor: the tag field keeps the focus after Enter (#1822)
- Notes: Ctrl moves and deletes by word, an emoji goes whole (#1824)
- Notes: a link in a table cell can be followed (#1820)
- Keyboard: arrows keep moving in the JSON explorer, edges and cards (#1818)
- HTTP: rows of a long answer fill the pane, as in the JSON tree (#1814)
- Menus: a filter starts over when its menu opens again (#1816)
- JSON explorer: Escape empties the search, the count follows the text (#1812)
- Code editor: Ctrl+/ keeps the caret on its text (#1810)
- Code editor: a double click selects the word under the pointer (#1807)
- Vault: a library damaged in its first page can be set aside (#1805)
- Preferences: a shortcut reset to its default can be applied (#1801)
- Request scripts: the global _ is lodash after a require (#1770)
- Notes: Shift+Tab, Delete and Backspace keep the caret in place (#1787)
- Notes: a page pasted keeps its words, cells and nested lists (#1791)
- Notes: marks, cells and code read back as they were written (#1785)
- Request scripts: a URL no script changes leaves as typed (#1768)
- JSON explorer: a character after half a pair is shown (#1773)
- Code editor: lines moved in a CRLF text keep their endings (#1779)
- Notes: a marker typed in its own list no longer undoes the list (#1789)
- Drawings: a text emptied is saved and undone like a deletion (#1793)
- Find bar: $1 in a replacement is the group whatever follows it (#1778)
- Request scripts: a form's file part is sent as a file (#1767)
- Folders: undoing a filing skips a folder deleted since (#1743)
- Revisions: a line kept in both texts no longer shows as removed (#1733)
- Calcul: an inch is exactly 96 pixels, and back (#1729)
- Calcul: a chain of powers such as 2 ^ 3 ^ 2 is read (#1728)
- Calcul: a date moved by years moves by years, not months (#1727)
- Todo lists: a line with only a marker gives no item (#1725)
- Dessin: a picture of exactly the 4 MiB limit is kept (#1724)

### 🧰 Under the hood

- HTTP history: the sealing test no longer fails by chance (#1859)
- Interface state: rules left without a test are held (#1857)
- Translations: unused texts removed (#1856)
- Application: unused code removed, interface modules private (#1853)
- Repository: no Node project at the root (#1848)
- Repository: reformatting commit left out of the blame (#1852)
- Repository: code formatted at 110 columns, with editor settings (#1851)
- HTTP: unit tests rewritten for the request, answer and dialogs (#1850)
- Notes: unit tests rewritten for the canvas, cards and overlays (#1849)
- Tools: unit tests completed for the answers, copies and errors (#1847)
- Interface: unit tests rewritten for the widgets (#1838)
- Interface: unit tests rewritten for the gate, preferences and palette (#1808)
- Interface: unit tests rewritten for the state and the services (#1802)
- Tools: unit tests rewritten for what each tool answers (#1803)
- Request scripts: unit tests rewritten for the engine and its API (#1799)
- Notes: unit tests rewritten for the rich text and its Markdown (#1798)
- Desktop: unit tests completed for the instance, dialogs and updates (#1797)
- Translations: unit tests rewritten for counts, dates and numbers (#1796)
- Drawings: unit tests rewritten for the editor, geometry and scene (#1794)
- JSON explorer: unit tests rewritten for the readers and the model (#1774)
- Code editor: unit tests rewritten for the buffer and the search (#1795)
- Tools: unit tests completed for conversions, text and comparisons (#1780)
- Database: unit tests rewritten for opening, the queue, errors and logs (#1783)
- Tools: unit tests completed for time and networks (#1781)
- Tools: unit tests completed for generators, keys and identities (#1782)
- Request scripts: unit tests rewritten for the host, sends and runs (#1775)
- HTTP sending: unit tests rewritten for what leaves and comes back (#1771)
- HTTP history: unit tests rewritten for masking and the store (#1759)
- HTTP collections: unit tests rewritten for the tree and services (#1764)
- WebSockets: unit tests rewritten for opening, messages and failures (#1763)
- Collection runs: unit tests rewritten for data, order and results (#1762)
- Code generation: unit tests rewritten for the request and options (#1761)
- GraphQL: unit tests rewritten for queries, variables and answers (#1760)
- HTTP cookies: unit tests rewritten for the jar (#1758)
- HTTP answers: unit tests rewritten for reading and extracting (#1757)
- HTTP environments: unit tests rewritten for sets and globals (#1756)
- HTTP requests: unit tests rewritten for bodies, headers and settings (#1754)
- Recovery: unit tests rewritten for setting a library aside (#1755)
- HTTP variables: unit tests rewritten for scopes and filling (#1753)
- Backups: unit tests rewritten for the copies and putting one back (#1752)
- Libraries: unit tests rewritten for the registry and services (#1751)
- Transfer: unit tests rewritten for import, export and merging (#1749)
- Vault: unit tests rewritten for the gate and the passphrase floor (#1750)
- Export format: unit tests rewritten (#1747)
- Attachments: unit tests rewritten (#1746)
- Folders services: unit tests rewritten (#1745)
- Spaces: the deletion test checks an index it filled (#1748)
- Folders: unit tests rewritten for the board and its geometry (#1744)
- Folders: unit tests rewritten for the store and the tree (#1742)
- Spaces: unit tests rewritten (#1740)
- Notes services: unit tests rewritten (#1739)
- Notes SQL: unit tests rewritten for what each read criterion keeps (#1737)
- Note history: unit tests rewritten for revisions and the trash (#1732)
- Tags: unit tests rewritten for renames, merges and bulk actions (#1738)
- Note copies: unit tests rewritten for duplicates, pictures and imports (#1736)
- Note store: unit tests rewritten for writing, sealing and fields (#1735)
- Notes index: unit tests rewritten for filling, writes and reads (#1734)
- Calcul: unit tests rewritten through what each line gives (#1726)
- Snippets: unit tests rewritten for language detection (#1730)
- Notes list: unit tests rewritten for search, orders and sections (#1718)
- Note model: unit tests rewritten for drafts, patches and previews (#1717)
- Notes: unit tests rewritten for fields, Markdown and conversions (#1716)

## [1.3.0] - 2026-12-01

### ✨ Added

- Linux: global shortcuts work under Wayland (#1704)

### 🔧 Changed

- Window: the title bar and its controls are the application's own (#1708)
- Notes filters: one menu per group, all in one row (#1707)

### 🐛 Fixed

- Global shortcuts: a letter is recorded as typed on Windows and Linux (#1706)
- Linux: closing the window keeps the application in the tray (#1703)
- Linux: the application starts without errors in the terminal (#1702)
- AppImage: starts where the deb does; a message instead of a crash (#1701)
- Linux packages: the deb and rpm carry the licence and release notes (#1700)

### 🧰 Under the hood

- Release workflow: the packages receive the signing key
- Shortcuts: Linux-only code no longer built on Windows and macOS (#1710)
- Release workflow: nothing is pushed before every package is ready (#1709)

## [1.2.2] - 2026-11-30

### ✨ Added

- Deletion: a space or a folder can put its notes in the trash (#1685)

### 🔧 Changed

- Unlock screen: an available update is offered there, not in a popup (#1684)
- Tag filters: tags shown without #, their count apart in a badge (#1679)
- Tag manager: a ticked tag fills the name field, a refusal is said (#1680)

### 🐛 Fixed

- Note editor: wrapped lines lit when selected, copied lists keep markers (#1682)
- About menu: no update status until asked; an available update is named (#1683)
- HTTP: the environment picker keeps the right margin of Save (#1677)
- Note editor: a double click selects the word, a triple the paragraph (#1681)
- Folders: an empty folder offers the Paste or create card (#1678)

## [1.2.1] - 2026-11-27

### 🐛 Fixed

- Windows: executable, shortcuts and taskbar show the DevNotes icon (#1666)

### 🌐 Website

- Website: French spacing, a capture of real notes, wider day scenes (#1663)
- Documentation: the version under the pages follows Cargo.toml (#1665)

### 🧰 Under the hood

- Application build: the icon's resource compiler built on Windows alone (#1667)
- Release notes: Documentation and Website sections, kept out of the app (#1664)

## [1.2.0] - 2026-11-26

### ✨ Added

- macOS: DevNotes installs on Apple Silicon and Intel Macs (#1660)
- About: Documentation replaces the Getting started walk (#1648)

### 🔧 Changed

- Update prompt: notes keep to additions, changes and fixes (#1658)

### 🌐 Website

- Website: new design with the app's capture and a developer's day (#1662)
- Website: language button and scrollable blocks named in full (#1652)
- Website: accessibility statement, and every page checked (#1651)
- Documentation: labels, shortcuts and links are checked (#1647)
- Website: social image, language pairs in the sitemap, stable build (#1650)
- Website: changing language keeps the section being read (#1649)
- Website: published when its sources change and after each release (#1640)
- Documentation: pages written once in Markdown, in both languages (#1639)
- Website: sources live in the repository, under website/ (#1638)

### 🧰 Under the hood

- Screens: the documentation window drawn in place of Getting started (#1661)
- Release workflow: a dry run shows what changes and builds nothing (#1659)
- Repository: migration plan and mockups removed, golden data reduced (#1657)

## [1.1.0] - 2026-11-25

### ✨ Added

- Tabs: a dragged tab is raised and outlined (#1632)
- Note menu: filing into folders stays usable with many folders (#1631)
- Notes: a drawing inserted in a Note can be resized (#1629)
- Drawing: an arrow is attached to the middle of a side (#1628)
- Drawing: an arrow's ends are moved, attached and detached (#1627)
- Drawing: zoom and pan the canvas (#1625)
- Tools: copy offers the raw value or the formatted value (#1623)
- Presentation: fixed title position, content aligned left (#1613)

### 🔧 Changed

- Notifications: messages shown in a corner of the window, not the title bar (#1633)
- Drawing: the eraser stays active until another tool is chosen (#1626)
- Luhn, IBAN: generate valid numbers and validate a number (#1622)
- Tools: Dates and Size modes shown together on one page (#1621)
- Code editor: Format is one amber split button with labelled settings (#1617)
- Notes: the side panel opens under the header bar, as full screen does (#1615)
- Notes list: j and k keep working after opening a note in the sidebar (#1607)

### 🐛 Fixed

- Note editor: a way out of a final code block (#1624)
- Tools: a block shown by a button appears in place, without moving (#1620)
- Unix permissions: a checkbox changes once when clicked (#1618)
- Presentation: a code block is shown whole, whatever its length (#1614)
- Buttons: New request has the same shape as New note (#1616)
- Presentation: slides no longer shift when moving between them (#1612)
- Drawings: previews load in lists instead of saying there is none (#1611)
- Sidebar editor: the unfolded header keeps all its information when narrow (#1610)
- Tags: the manage popup has a fixed height and a scrollbar (#1609)
- Title bar: Notes, Tools and Http buttons keep one size on every page (#1608)
- Note menu: the Priority submenu closes when the pointer leaves it (#1606)
- Filtered dropdowns: a click in the filter keeps them open (#1605)
- File menu: the Quit confirmation is red and visible (#1604)
- New note: the New badge beside Note in the menu is removed (#1603)
- Pointer: I-beam over the passphrase field, hand over folder rows (#1602)

### 🔒 Security

- Dependencies: url updated to 2.5.9 (RUSTSEC-2026-0592) (#1636)

### 📖 Documentation

- README: the animated captures are redone in a single theme (#1634)

### 🧰 Under the hood

- Tabs: a dragged tab keeps the system's pointer (#1635)
- E2E: passphrase typed once the unlock panel is at rest (#1619)

## [1.0.3] - 2026-11-18

### ✨ Added

- HTTP tabs: tabs can be reordered by drag, middle click closes one (#1560)

### 🔧 Changed

- Folders: dragging a folder onto another space moves it with its notes (#1563)
- HTTP: Headers tab lists default headers and own headers as a table (#1557)
- Sidebar: folders indented by less per level (#1549)

### 🐛 Fixed

- Identity tool: lists are built into the executable (#1561)
- Cards: a task list's preview shows a progress bar and done/total (#1552)
- Board: the editor panel stays open while the next note loads (#1555)
- Sidebar toggle: same place in every area and page (#1559)
- Mouse pointer: hand over controls, I-beam over text, grab over what moves (#1558)
- HTTP: hovering a variable shows its value (#1556)
- Note editor: the body is no longer drawn over the header while editing (#1554)
- Editor: expanded note stays in the notes zone, under the top bar (#1553)
- Cards: selection checkbox stays in place, its tick is amber (#1551)
- Menus: a dropdown is as wide as its longest entry (#1550)

## [1.0.2] - 2026-11-18

### ✨ Added

- Icon buttons: name and shortcut shown on hover (#1527)

### 🔧 Changed

- Rendering: socket log filtered once per change, board lookups by set (#1547)
- Rendering: per-frame copies and searches done once per change (#1542)
- Interface: one way to close, colours in their role (#1540)
- Layout: status and selection bar no longer cover or shift content (#1529)
- HTTP: request URL and tabs usable in a narrow window (#1528)
- Cards: previews computed by the core, not while drawing (#1533)
- Notes rail: full names readable, width adjustable (#1526)

### 🐛 Fixed

- App state: one answer to who has the keyboard (#1541)
- Interface: modals in the dialog stack, accessible names translated (#1539)
- Limits: tools, runs and attachments bounded in size and time (#1535)
- Core: bulk undo restores dates; failures shown; rules defined once (#1534)
- Library lock: attachments and exports read files outside it (#1531)

### 🗑️ Removed

- Application: lighter binary and memory; Mermaid blocks shown as code (#1525)

### 🧰 Under the hood

- App state: actions applied in a file per area (#1545)
- Engine: serde only on what is written; services borrow what they read (#1543)
- Interface: one confirmation in place, one page shell, one panel modal (#1544)
- Structure: backups setting read by the shell, language tables merged (#1532)
- Theme: spacing, text sizes and radii become tokens (#1538)
- Engine: IPC-era shape and dead code removed (#1537)
- E2E: a control is clicked once its place holds in two reads (#1536)
- HTTP engine: send and run orchestration in their own files (#1530)

## [1.0.1] - 2026-11-13

### 🐛 Fixed

- Robustness: no panic on accented text, deep nesting; lock recovered (#1519)
- Code generation: PowerShell and curl quoting safe; cookie order kept (#1517)
- Tools: secrets cleared on leaving; Cron weekend right on Sundays (#1515)
- Core: TLS setting for WebSockets, failed preference writes logged (#1511)
- Libraries: an unreadable registry is set aside, never overwritten (#1512)
- Search: Notes and drawings found by the text they show (#1514)
- Files: key file, registry and exports survive a power cut (#1499)
- Calcul: a short date before accented text no longer closes the app (#1497)

### 🔒 Security

- Storage: bundled SQLite updated past RUSTSEC-2026-0459 (#1516)
- Desktop: outside actions and release profiling refused (#1518)
- Signing job: third-party actions pinned to a commit (#1507)
- Script libraries: watched, audited and rebuilt in CI (#1513)
- Linux: rustix updated past RUSTSEC-2026-0486 (#1509)
- Import: a protected export's key cost is bounded before deriving (#1505)
- Request scripts: file reads limited to what the user allowed (#1504)
- Log: errors no longer write what the user typed (#1498)

### 🧰 Under the hood

- Screen tests: clipboard and opener injected (#1508)

## [1.0.0] - 2026-11-09

### 📌 In short

- **A native application.** DevNotes is now one Rust program drawing its own window: no browser engine inside, no WebView2 to install on Windows, no WebKitGTK on Linux. It holds the open library in memory to search, sort and draw it without reading the disk again, and every screen keeps its look and its behaviour.
- **New packages.** Windows: an installer for you alone, without administrator rights (no more `.msi`). Linux: AppImage, `.deb` and `.rpm`. The installer and the AppImage update themselves, signed and checked as before. The libraries of an earlier version open as they are.
- **What looks different:** emoji in your notes are drawn in one colour; the date picker and the tooltips are drawn by the application; there is no spell checker; Mermaid diagrams are drawn by a native renderer, close to Mermaid's but not identical; code colouring splits some tokens differently; images other than PNG, JPEG, GIF, WebP, BMP and ICO open with your system's viewer, and an animated GIF shows its first frame.
- **On a Wayland session without XWayland** (rare: DevNotes uses X11 whenever it is there), the window's position is not restored, closing to the tray minimises, a file cannot be dropped from the file manager, and HTML pasted into a Note keeps its text only.

### 🔧 Changed

- Release binary: size weighed against speed, the fast profile kept (#1450)
- Release notes: a version opens on a summary written by hand (#1448)
- Release workflow: NSIS, AppImage, deb and rpm packages built and signed (#1446)
- Version: one workspace version for every crate (#1445)
- Note editor: full screen laid out per kind, with a details column (#1443)
- Cards: title bar, 3 to 5 lines of preview, status line (#1441)

### 🔒 Security

- Advisories: SQLite's WAL advisory ignored until diesel accepts the fix (#1452)

### 📖 Documentation

- Guides: architecture, security, contributing and README describe the egui application (#1453)

### 🧰 Under the hood

- Release check: clean install and update 1.0.0 to 1.0.1 tested in CI (#1447)
- Scenarios: a click waits until its control has a place on screen (#1449)
- Workspace: dependencies declared once, e2e at root, old front removed (#1444)
- Note editor: opens beside the cards, J/K step from note to note (#1442)
- Docs clean doc folder and add recette data files
- Add mockups for new note design

## [0.16.2] - 2026-10-27

### ✨ Added

- Identifiers: a decoded date is also given in local time (#1103)

### 🔧 Changed

- Scripts: the order shown says which way the scripts run (#1118)

### 🐛 Fixed

- Shortcuts: a field says when its combination is held elsewhere (#1107)
- Export: a CSV opens with its accents and columns in a spreadsheet (#1117)
- Keyboard: Ctrl+1/2/3 focus the area, and ↓ leaves the search (#1109)
- Cards: tags end on whole words, never cut mid-word (#1111)
- JSON generator: documents keep the template's key order (#1116)
- Shortcuts: a global combination already used is refused by name (#1106)
- Calcul: a line's precision is shown, Auto keeps four significant figures (#1100)
- Runner: a cancelled run says it was cancelled (#1113)
- Notes: Ctrl+Alt+1/2/3 set headings on an AZERTY keyboard (#1108)
- HTTP: a multipart file part is sent with its type (#1112)
- Attachments: an opened file keeps its own name (#1110)
- Shortcuts: a reserved canvas key is refused with a message (#1105)
- Snippets: « Aller à la ligne : » is spaced like French text (#1102)
- Search: an empty result offers « Effacer la recherche » (#1101)
- HTTP: a saved response proposes an extension from its type (#1104)
- Todo lists: Enter moves the caret to the new item (#1099)

### 🔒 Security

- HTTP: secrets echoed in a response are masked (#1115)

## [0.16.1] - 2026-10-27

### 🐛 Fixed

- Notes: a plain click on a link places the caret without opening it (#1079)
- Backups: a restored copy shows at once, without a reload (#1087)
- Dessin: an imported drawing shows its preview on its card (#1086)
- Notes: formatted text pasted into an empty Note keeps bold and links (#1081)
- Notes: « Insérer un dessin » says when there is no drawing (#1085)
- Dessin: C on a drawing's card copies no scene (#1084)
- Dessin: Escape clears the selection before closing (#1083)
- Notes: « 2 * 3 * 4 » stays as typed, without italics (#1080)
- Notes: a banner over the editor takes its first click (#1078)
- Editor: a click on another card opens it (#1077)
- Notes: a new note titled and closed with Escape is kept (#1076)
- Notes: an expiry three days away reads « dans 3j » all day (#1074)
- Palette: a title holding the words comes before a body match (#1070)
- Search: a snippet's context is searched and shown on its card (#1068)
- Fields: the card's fill form says the values were filled in (#1073)
- Attachments: the card's count follows an added or removed file (#1075)
- Copies: « Accuser chaque copie » off silences the card's message (#1072)
- Snippets: the Format tooltip names the language, not its badge (#1065)
- Wording: a count of one reads in the singular (#1066)
- Palette: « Rien ne correspond » shows beside the create option (#1071)
- Filters: the Format and Tags facets show their counts (#1069)
- Scripts: a syntax error says the script is not valid JavaScript (#1062)
- HTTP code: unresolved variables leave the URL as written (#1061)
- JSON explorer: « Copier la valeur » copies a string without quotes (#1067)
- Runner: a request added shows in the run order, which is kept (#1064)
- Runner: a data file neither CSV nor JSON says so (#1063)
- HTTP: « Name: value » typed in a header name trims the value (#1060)
- JSON generator: a text seed gives the same documents every time (#1058)
- Export: each export proposes a file name of its own (#1059)
- Subnets: a plan places a two-host need in a /30 (#1054)
- Tools: the YAML merge key « << » is applied (#1057)
- Durations: « 90 min » is written PT1H30M (#1056)
- Hashes: « zzz » reads as neither hex nor base64 (#1055)

### 🔒 Security

- Advisories: tokio, ctutils patched; a failed audit stops no other run (#1097)

### 📖 Documentation

- Changelog: 0.13.0 to 0.15.0 list features as Added, fixes as Fixed (#996)

### 🧰 Under the hood

- HTTP headers: the space typed after the colon is checked end to end (#1082)

## [0.16.0] - 2026-10-21

### ✨ Added

- Notes: « Dessin », a kind for sketches, exported and embedded in a Note (#995)
- Notes: « Présenter » shows a Note full screen, a section a slide (#993)
- Notes: mermaid code blocks drawn as diagrams (#992)

### 🔒 Security

- HTTPS: a distrusted intermediate certificate is refused (#994)

## [0.15.0] - 2026-10-20

### ✨ Added

- Folders: new sub-folder from a folder's menu (#989)
- Folders: folders inside folders, a board opened at any level (#987)
- Code editor: 142 languages, coloured alike on cards and in the editor (#986)

### 🐛 Fixed

- Rails: a row let go after a drag never opens, whatever the timing (#991)

## [0.14.0] - 2026-10-20

### ✨ Added

- HTTP: run a collection or a folder over iterations and a data file (#984)
- HTTP: a console with the traffic, script logs and errors (#983)
- HTTP: a response value kept in a variable for the next request (#982)
- HTTP: named tests after the response, with a Tests tab of results (#981)
- HTTP: scripts run before the send and after the response (#980)
- HTTP: dynamic variables, and a sandbox to run request scripts (#979)

### 🐛 Fixed

- Scripts: timers due together fire in the order of their deadlines (#985)

## [0.13.1] - 2026-10-19

### ✨ Added

- Calcul: compound interest, returns, present value and loans (#976)
- Calcul: every percentage form, fractions, multipliers and proportions (#975)
- Calcul: rounding, functions, bases and bits, CSS units and frequencies (#974)
- Calcul: up to 14 decimals, a number format and a date format (#973)
- Calcul: operators in words, labels, scales and the previous result (#972)
- Calcul: one table of words, and a rule when a name collides (#971)

### 🐛 Fixed

- Calcul: fixes to totals, finance forms, long roots and copied results (#978)

### 📦 Dependencies

- Dependencies: zip moves to 9.0.5, past three security advisories (#970)

## [0.13.0] - 2026-10-17

### ✨ Added

- Notes: a fourth kind, Calcul, that computes each line as typed (#945)
- Palette: one search over notes, requests, tools, spaces and commands (#944)
- Tools: fill a tool's input from a note, a snippet or a todo list (#943)

## [0.12.2] - 2026-10-16

### ✨ Added

- Code editor: highlight {{fields}} where they are written (#903)
- Note editor: find and replace with Ctrl+F and Ctrl+H (#902)
- First launch: new sample notes and guide chapters (#904)
- Selection: remove a tag, pin and unpin, each with undo (#900)
- Editor: convert a note between snippet, Note and todo list (#901)
- Tools home: more columns on wide screens, results in two columns (#899)
- Notes: reopen a library on the space and folder it was left on (#895)
- Trash: search deleted notes and restore all results at once (#898)
- Todo lists: paste lines as items, split and join items at the caret (#897)
- Shortcut sheet: add the Note editor's keys and Tab in code (#893)
- Ctrl+K: focus the tools search when the tools are on screen (#894)

### 🔧 Changed

- Capture: save prose as a Note, and the palette query as a title (#896)
- Delete space: say how many notes move and that its folders go (#890)
- UI texts: fix outdated labels in history, Prettier, trash, preferences (#889)
- Canvas: Note excerpts in the text font, folder list named after it (#888)

### 🐛 Fixed

- Attachments: name the file and the 10 MB limit when it is too large (#891)
- Export: say there is nothing to export before any dialog (#892)
- JSON explorer: show the selected value at full height in the panel (#884)
- Fields form: open with the focus in the first empty field (#882)
- Editor: keep a tag typed without Enter when the field or editor closes (#881)
- Cards: show a todo list's two rows whole, keep the date in the footer (#887)
- Notes: undo moving one note to another space, its folder too (#885)
- Title bar: keep the note title readable, wrap the row below it (#886)
- Quick palette: copy the whole snippet as is, not its first lines (#883)

### 🔒 Security

- TLS: update rustls to 0.23.46, fixing four RustSec advisories (#938)

### 📖 Documentation

- Tickets: titles say what changed, and name no other software (#935)

### 🧰 Under the hood

- Keep commit kinds out of the area of a title
- Open popovers in the unit tests
- Pipeline: stop every job as soon as one fails (#942)
- Stop the e2e profile's leftover WebView2 before wiping it, so the next scenario of a group starts on Windows
- Drop versioning-strategy from Dependabot's Cargo entry
- Dependabot: raise Cargo.toml with Cargo.lock in Rust updates (#936)
- Pipeline: e2e scenarios in three groups per OS, not one job each (#937)

### 📦 Dependencies

- Bump the rich-editor group with 7 updates (#940)
- Bump the crypto group across 1 directory with 2 updates (#939)
- Bump the angular group across 1 directory with 8 updates (#855)
- Bump the lint-and-format group across 1 directory with 2 updates (#828)
- Bump uuid from 1.27.0 to 1.28.0 in /src-tauri in the rust-other group across 1 directory (#829)
- Bump jsdom from 30.1.1 to 30.1.2 in the unit-tests group across 1 directory (#831)
- Bump diesel from 2.3.13 to 2.3.14 in /src-tauri in the storage group across 1 directory (#822)
- Bump the network group across 1 directory with 4 updates (#825)

## [0.12.1] - 2026-10-15

### 🔧 Changed

- Code editor: new find-and-replace bar with match count and options (#854)
- Editor: fold the header with one button, the fields panel separately (#853)
- Code editor: indent a wrapped line like the line it continues (#852)

## [0.12.0] - 2026-10-14

### ✨ Added

- Edit snippets in CodeMirror (#848)
- Show the code and the graph or the tree side by side (#842)
- Explore XML snippets like JSON (#840)
- Explore TOML snippets like JSON (#838)
- Explore YAML snippets like JSON (#837)
- Move the JSON graph's nodes (#835)
- Collapse the JSON explorer to its root (#834)
- Filter long choice menus, the formats first (#832)

### 🧰 Under the hood

- Keep the HTTP tree inside the rail's box (#847)
- Bound each WebDriver command, and stop the e2e run at its first failure (#845)
- Keep the e2e logs of every attempt (#844)
- Stop the CI run when an e2e scenario fails (#841)
- Skip the build, tests and scenarios for a documentation-only pull request (#836)
- Wait for the canvas to narrow before reading it in 05-spaces (#833)
- Rewrite the README as an overview of the three areas (#821)
- Check dependencies weekly, grouped by kind (#820)

## [0.11.0] - 2026-10-13

### ✨ Added

- Generate a request's code for twelve more languages (#806)
- Generate a request's code for fetch, axios, undici and Angular's HttpClient (#805)
- Generate a request's code for cURL, HTTPie, wget and PowerShell (#804)
- Show a secret variable by its name once the request left, in the timeline and the history (#803)
- Resolve variables at every level, and show where each resolves from (#802)
- Define environments and global variables, pick the active one in the tab bar, and ask before a protected one sends (#801)

### 🐛 Fixed

- Bring the cookie jar closer to a browser's (#807)

### 🧰 Under the hood

- Remove the copy of the architecture doc pasted inside its own code generation section (#816)
- Run each E2E scenario in a job of its own, on a binary built once per platform (#813)

## [0.10.2] - 2026-10-13

### 🔧 Changed

- Open a submenu as the pointer rests on its entry (#810)
- Drop the tools home's offline band (#809)
- Fictitious identity: no watermark and no note under the card, two facts kept on their rows (#800)

### 🐛 Fixed

- Keep every header control on one line, and take two rows when one does not hold (#811)
- Float the « Nouvelle requête » menu in the top layer (#799)
- Read a keydown with no key as no keystroke (#798)
- Read what a version branch brings into the release notes (#709)

### 📖 Documentation

- Write the 0.10.1 section of the changelog with what the version branch brought (#786)

### 🧰 Under the hood

- Give each CI job a cargo cache that holds what it compiles (#790)

## [0.10.1] - 2026-10-12

### ✨ Added

- Draw a fictitious person of twelve more countries, each under its own numbers (#781)
- Draw a fictitious person as a card, every number passing its own check (#777)
- Decide how a fictitious identity gets its names (#776)
- List and count the runs of a cron expression between two moments (#775)
- Give Base64 the width of the window, a long result a block of its own, and show a decoded picture (#773)
- Star a tool (#771)
- Search the tools by category and inside the references, open a result on Enter, and keep five recents in the rail (#770)
- Move the line between a request and its answer, clear an answer, and draw its status to be read (#768)
- Create the collection or the folder a first save lacks, from the save dialog (#766)
- Show and say where a row lands when it is moved with the keys in the HTTP rail (#764)
- Widen the history's list, delete one send, reopen a send in its own request (#761)
- Show that a request is on its way (#750)

### 🔧 Changed

- Keep the names in one list (#784)
- Ship the identity lists as files beside the application, and say when one cannot be read (#782)
- Say an example is no schema, name what each mode expects, and keep the seed at its field (#774)
- Tell the rail's « + » from the tabs', name « Nouvelle requête », and keep a name whose field is left (#763)
- Choose GraphQL or a WebSocket when a request is created, not among the methods (#762)
- Name a WebSocket's failures as a request's, send its message on Ctrl+Enter, ask before closing it (#760)
- Say what a GraphQL query and its variables lack before it is sent, and open on its errors (#759)
- Say it when a GET carries a body (#756)
- Draw the three rails in one frame, at one width, resizable in each (#754)
- Rename three tools after what they do (#745)
- Call the notes' first view « Liste » (#744)

### 🐛 Fixed

- Start a header table's change from what it last emitted (#779)
- Say when a text is no structure rather than read it as YAML, and call the tab « Données » (#772)
- Ask before the page goes away with requests that are not saved (#767)
- Say which open requests lose unsaved changes before a deletion takes them (#765)
- Keep a cookie set on a redirect, and send it to the page it leads to (#758)
- Refuse a header that cannot be sent where it is typed, and name it when it fails (#757)
- Send a User-Agent by default, and list what a request sends unasked (#755)
- Keep one name for a request, in the rail and in its tab (#753)
- Hold a choice menu's panel to its entries' width (#752)
- Hide and show the rail as one state in the three areas (#751)
- Say a timeout and a redirect too many with the value in force, and who set it (#749)
- Pack the tools home's panels by column (#746)
- Let the sentences under a request's fields take their own width (#748)
- Open a choice menu's panel in the top layer, above its trigger when the room under is short (#747)

### 🔒 Security

- Mask what the history kept of a secret, seal its method and status, and write down every column (#769)

### 🧰 Under the hood

- Version the Claude Code skills and the agent rules (#707)

## [0.10.0] - 2026-10-07

### ✨ Added

- Manage cookies and transport settings (#704)
- Exchange WebSocket messages from Rust, with a live log and messages kept to send again (#703)
- Send GraphQL requests, and read their errors apart from their data (#702)
- Keep the history of what was sent, masked and sealed, to read again or reopen (#701)
- Read the response (#700)
- Send a request from Rust, and show its status, time, size and body (#699)
- Give a request a body and an authentication, and its folders and collection settings to inherit (#698)
- Compose a request in a tab of its own (#697)
- Browse HTTP collections in their rail (#696)
- Store HTTP collections in the library (#695)

## [0.9.3] - 2026-10-07

### ✨ Added

- Add a CIDR subnet calculator to the tools (#690)
- Add a QR code generator to the tools (#689)
- Add Markdown and Mustache cheat sheets to the references (#685)
- Add a regex cheat sheet to the references (#688)
- Add the ASCII table to the references (#687)
- Add common ports and Unix signals to the references (#686)
- Add HTTP headers and MIME types to the references (#684)
- Open the References category with HTTP status codes (#682)

### 🧰 Under the hood

- Check the milestone branches in CI (#694)
- Bump the version to 0.9.3
- Lay the references out in columns, one card a group (#692)

## [0.9.2] - 2026-10-06

### ✨ Added

- Compare YAML, TOML and XML as values in the diff's structured mode (#681)
- Give the data sizes a second tab (#675)
- Give the dates tool a second tab (#674)
- Make the diff a text tool, with a text mode beside the structured one (#678)
- A sample for every tool (#651)
- Open a new note as the kind the preferences name (#644)
- Show the update prompt's notes as formatted text, read by Rust (#647)
- Count a text as a reader and as a program do, and its characters' frequencies (#554)
- Draw and read back ULID, NanoID, CUID2, ObjectId and KSUID beside UUIDs (#553)
- Six more cases, and a list converted line by line (#552)
- Decode a JWT, read its dates and verify an HMAC signature (#551)
- Check a Luhn number and an IBAN, and give the right check digits (#550)
- Keep a Unix mode's octal, letters and boxes in step (#549)
- Answer the usual questions about a percentage, exactly (#548)
- Write a data size in every unit, exactly (#547)
- Read a cron expression aloud and list its next runs (#546)
- Place one time in several zones (#545)
- Read a date or a timestamp in every form (#544)

### 🔧 Changed

- Write a text in every base at once, and read a pasted one by its shape (#677)
- Convert between two equal panels with a swap, and leave out a key TOML has no null for, naming it (#676)
- Lay the colours out as in the mockup, and offer the nearest text colour that reaches the contrast (#673)
- Lay the Unix permissions out as in the mockup, and warn of a mode that is probably a mistake (#672)
- Lay the check digits out as in the mockup, read a French IBAN in its parts, and keep it out of notes (#671)
- Hold the Lorem ipsum in one card that says what it holds, and say its bound rather than clamp quietly (#670)
- Lay the time zones out as in the mockup, and keep their list in the preferences (#669)
- Lay the data sizes out as in the mockup, and write a value too small for its decimals as a power of ten (#668)
- Lay the dates tool out as in the mockup (#667)
- Make the URL parser a tab of the URL tool, over one shared text (#666)
- Lay the identifiers out as in the mockup (#665)
- Show every digest at once, and read a pasted one by its shape before comparing it (#664)
- Read the text statistics' counts without a copy button on each (#663)
- Make the slug a row of the case converter, and drop its own tool (#662)
- Lay the case converter out in two columns, its cases in two groups, with options (#661)
- Tell the rail's section title, its tools and the recents apart (#660)
- Put the tools' promise in a banner at the top of their home (#659)
- Move the priority, the pin and the marks to the card's footer (#645)

### 🐛 Fixed

- Keep the bindings exporter out of the installers (#658)
- Pick a code block's language from the themed menu (#643)
- Keep every line of a Note's preview whole (#646)

### 🧰 Under the hood

- Read the .deb's executables without a leading ./ in the release check
- Revert "chore(release): v0.9.2"
- Bump the version to 0.9.2
- Wait for the copied row's tint in the identifiers spec (#679)
- Port the XML reader to quick-xml 0.42 and the decoders to base64 0.23 (#650)
- Bump Tauri's two halves as one, and keep Dependabot from splitting them (#649)
- Give Dependabot's pull requests a section of their own in the changelog (#648)
- Bump the version to 0.9.1

### 📦 Dependencies

- Bump getrandom from 0.3.4 to 0.4.3 in /src-tauri (#559)
- Bump sha3 from 0.11.0 to 0.12.0 in /src-tauri (#655)
- Bump the angular group across 1 directory with 8 updates (#653)
- Bump the npm-minor group across 1 directory with 17 updates (#657)
- Bump the actions group across 1 directory with 2 updates (#642)
- Bump the rust-minor group across 1 directory with 3 updates (#680)
- Bump the tauri group across 1 directory with 2 updates (#656)
- Bump jsdom from 29.1.1 to 30.1.1 (#562)

## [0.9.0] - 2026-09-29

### ✨ Added

- Generate JSON and Lorem ipsum, and compare two JSON documents (#536)
- Convert JSON to and from TOML, XML and YAML (#535)
- Convert colours and check their contrast (#525)
- Generate passwords and UUIDs (#523)
- Hash and HMAC a text or a file (#522)
- Encode and decode URLs and Base64 (#521)
- Keep a tool's result as a note (#520)
- Convert case, slugify, parse URLs and fix line breaks (#519)
- Give the tools a home (#518)
- Switch between the Notes and Outils areas (#517)

### 🧰 Under the hood

- Describe a tool's answer by the request it answers (#524)

## [0.8.0] - 2026-09-29

### ✨ Added

- Explore a JSON snippet as a graph or a tree (#516)
- Set Prettier's style for the library (#515)
- Format a snippet with Prettier (#513)
- Model a JSON document for the visualiser (#514)
- Add SCSS and GraphQL to the languages (#512)

### 🧰 Under the hood

- Bump the version to 0.8.0

## [0.7.0] - 2026-09-29

### ✨ Added

- Choose the sort and the grouping from the topbar (#510)
- Group the canvas by date, priority or format (#509)
- Sort the canvas (#508)
- Filter the canvas by priority (#507)
- See and set a note's priority on the canvas (#506)
- Give a note a priority (#505)

### 🧰 Under the hood

- Bump the version to 0.7.0

## [0.6.0] - 2026-09-28

### ✨ Added

- Filter the canvas by kind, with counts (#504)
- Hold code blocks in a Note (#503)
- Show a Note's structure on its card (#502)
- Write a Note in an editor of its own (#501)
- Create a Note from the menu and the keyboard (#500)
- Make Note a kind of its own (#499)

### 🧰 Under the hood

- Bump the version to 0.6.0
- Stop re-rendering every card on a click, and bring the initial bundle back under budget (#442)
- Stop queuing stale queries behind the lock, and read the library through a mapping (#445)

## [0.5.2] - 2026-09-25

### 🧰 Under the hood

- Bump the version to 0.5.2 (#441)
- Indent with Tab in the note editor (#440)
- Write Text notes formatted, stored as Markdown (#438)
- Duplicate a note from the card menu (#437)
- Give DevNotes a logo of its own (#436)
- Keep the titlebar above the editor in full screen (#435)
- Make the README a front page, with a smooth 1080p tour and the quality badges (#429)

## [0.5.1] - 2026-09-24

### 🔧 Changed

- Let the gate be read and filled, and take the dead controls off the titlebar (#416)
- Raise the passphrase floor to twelve (#414)

### 🐛 Fixed

- Carry the attachments in the launch copy, unless told not to (#413)
- Write what is still behind a debounce before quitting (#412)
- Name a library that lost its key file, and bound the cost it asks for (#409)
- Seal, measure and bound what an import brings in (#407)

### 🔒 Security

- Say what a stolen file gives away, and what the heap holds (#415)
- Say what keeps attach_file harmless, where it will be read (#410)

### 🧰 Under the hood

- Bump the version to 0.5.1 (#427)
- Keep the docs a description of the code, not its history (#426)
- Make the Compact e2e step assert the library rail every time (#425)
- Put autocomplete back to off on the passphrase fields (#424)
- Take QuitGuard back out (#423)
- Hard-link the attachments into the launch copy (#418)
- Let Compact reach the topbar, the library rail and the dialogs (#411)

## [0.5.0] - 2026-09-24

### ✨ Added

- Record who holds the lock, and keep the one there is (#403)
- Send previews in the lists, and read a note whole by id (#402)
- Read a filtered query's side tables for the notes it fetched (#398)
- Do the write paths' work once, in SQL where it can be (#395)
- Let an open library carry its directory (#386)

### 🔧 Changed

- Rename tags with one command, and count the trash the way it is touched (#388)
- Give a refused library operation a code of its own (#385)

### 🐛 Fixed

- Clear the five reliability issues holding the front's gate on main (#390)
- Translate choice labels where they are drawn (#368)
- Hold the board and the date view to one matching rule (#370)
- Report a failure one way, synchronous throws included (#369)
- Run vault_state off the main thread (#367)

### 🗑️ Removed

- Open libraries from 0.2.0 on, and refuse a keyless database (#377)
- Remove what nothing uses (#378)

### 🔒 Security

- Wipe an export's passphrase like the library's (#371)

### 📖 Documentation

- Keep one short line per trap in CLAUDE.md, and the detail in architecture (#408)
- Keep the reason in the front's comments and drop the story (#405)
- Keep the reason in the crate's comments and drop the story (#404)

### 🧰 Under the hood

- Bump the version to 0.5.0 (#406)
- Share the Rust test fixtures once, and let tempfile clean up (#401)
- Let "library" mean one thing on each side (#400)
- Put the Sonar marker on the try, where S4822 reports (#399)
- Give the stores and dialogs with logic a spec of their own (#396)
- Mark the synchronous-throw try as deliberate for Sonar (#397)
- Say each store move once, and ask the model for the rules (#394)
- Let the linter hold member order and one import style (#393)
- Decorate a card once, and fold the paired commands (#392)
- File the front-end by what it is, and close menus on Escape by default (#391)
- Lay the notes page out as four zones (#387)
- Let the note editor talk to its stores, one way (#384)
- Let the folder and space editors act for themselves (#383)
- Name file errors in one place, and keep AppError to the commands (#382)
- Take the undo and the batch writes out of NotesStore (#381)
- Say more with the Rust types, and repeat less (#380)
- Typecheck the e2e suite as part of the lint (#379)
- Write the stores' signal plumbing once (#376)
- File the e2e page objects by area of the screen (#374)
- Spell every name a library is made of once (#373)
- Fail the pull request when the front quality gate fails (#372)

## [0.4.1] - 2026-09-23

### ✨ Added

- Name the library on the gate, and offer the others there (#327)

### 🔧 Changed

- Go back to a version rather than adding one, and show it first (#335)
- Toggle the titlebar's theme between light and dark (#334)
- Draw the header's icons as paths, and the filters as a funnel (#333)
- Give the editor's space and folder a band of their own (#332)

### 🐛 Fixed

- Tint the board's bands with a colour the browser accepts (#331)
- Swallow the context menu wherever a right-button sweep ends (#330)
- Stretch the board surface to the whole of the dotted ground (#328)
- Reload the front end when switching libraries (#326)

## [0.4.0] - 2026-09-22

### ✨ Added

- Hold several libraries, with a registry beside them (#315)
- Keep the body an edit replaced, so a snippet that worked comes back (#314)
- Give a forgotten passphrase a way out of the gate (#313)
- Show the backup copies, and let one be put back (#312)
- Apply the preferences on a button, not as they are typed (#311)
- Split the preferences into three pages, and make the keys movable (#310)
- Turn the guide into a walk with a picture at each step (#309)
- Put the release's notes in the update prompt, and show them (#307)
- Score the language instead of ordering the guesses (#308)
- Put the theme beside the language, where it belongs (#306)
- Let the interface move, in two durations and one off switch (#303)
- Make the card's menu complete, and let the editor move a note (#302)
- Give the card's first line back to the note (#301)
- Sweep a selection band with the right button (#300)
- Tick a whole folder from the menu that already knows what it holds (#299)
- Split the board's tidy-up in two, and pan back to what it wrote (#298)

### 🔧 Changed

- Get the header down to one row, and the first card into the top half (#305)
- Take the operating system's chrome out of the window (#304)

## [0.3.3] - 2026-09-21

### 🔧 Changed

- Say on the desktop that the palette copied something (#292)

### 🐛 Fixed

- Remove the no-folder count rather than move it again (#296)
- Let Escape take the note back while the bar is still offering (#294)
- Make Tab an arrow in the palette, and hold the focus in the field (#288)
- Count the columns a zone actually flows (#291)
- Stage which folder a drop put a card in, not only where (#290)
- Open a palette result the canvas is not holding (#289)
- Say on the card how to call an armed deletion off (#287)
- Leave the focus ring room inside the rail that scrolls (#286)

### 🧰 Under the hood

- Adding a language is five edits, and one of them no type catches (#278)

## [0.3.2] - 2026-09-21

### 🐛 Fixed

- Give every format a badge, and a sweep that says when one has none (#275)
- Split the accent into a surface, a line and a label (#271)
- Ask twice before the Delete key trashes a note (#273)
- Anchor the no-folder count to the board's corner (#270)
- Give the search field a cross that empties it, and the filters a button (#272)
- Open a zone far enough for the card filed into it (#269)
- Make the search placeholder fit, and keep the long form as a tooltip (#266)
- Read an entry's emphasis in Nouveautés instead of printing it (#268)
- Draw a note opened from the palette in front of a help panel (#267)
- Put the keyboard legend on the bottom edge (#265)
- Keep the create slot inside an opened folder (#264)
- Stamp an export name with the local day and minute (#263)
- Hold a dropped card until a view comes back carrying it (#262)
- Say where the keyboard is, on the four controls that did not (#261)
- Make the copy key copy what the card copies, and say which note (#260)
- Open on Enter in the palette, copy on Ctrl+C (#259)
- Give a card with no place a seat nothing is standing on (#258)
- Leave the keyboard where it is when a card is rebuilt (#257)

### 🧰 Under the hood

- Bring the reference in line with what v0.3.2 changed (#276)
- Implement SonarQube scans in CI workflow (#228)
- Implement SonarQube scans in CI workflow (#227)
- Implement SonarQube scans in CI workflow (#226)
- Implement SonarQube scans in CI workflow (#225)

## [0.3.1] - 2026-09-18

### ✨ Added

- Let the library rail go down to 160px (#213)
- Spend a card's two rows on what is left to do (#206)
- Cards and zones land where they are dropped, and nothing lines up (#172)
- The library as a tree, in a rail that hides (#168)

### 🔧 Changed

- Make a destructive action look like one before it is pointed at (#194)

### 🐛 Fixed

- Wait on a condition in every scenario that reads after one (#209)
- Hand the format ring down to the badge that draws it (#208)
- Draw the badge whole, with one ring around the selected one (#205)
- Draw every row of a todo list inside the card that holds it (#204)
- Count with a plural rather than an apologetic "(s)" (#199)
- Move the focus among the cards as they are on screen (#198)
- Give a badge's label something to be read against (#196)
- Wait on a condition, not on a duration (#195)
- Give every control a box a pointer can hit (#193)
- Make every text colour legible on the surface it is drawn on (#192)
- Contain the name an attachment is written under (#187)
- The title starts where the buttons end (#174)
- The grip and the selection tick share one corner (#171)
- A card dragged out of a folder leaves nothing under the pointer (#170)
- A todo list on the board cannot be ticked (#169)
- Choosing a note in the palette hides the window instead of opening it (#173)

### 🔒 Security

- Retire a passphrase everywhere this application put a copy (#189)
- Measure the key derivation where it cannot be a debug number (#188)

### 🧰 Under the hood

- Rename the application to DevNotes (#211)

## [0.3.0] - 2026-09-17

### ✨ Added

- A workspace, not a pile (#153)

## [0.2.0] - 2026-09-16

### ✨ Added

- Say what a bulk action touches, and offer to take it back (#146)
- Check the library is sound, and offer a way out when it is not (#145)
- Take a rolling copy of the library at launch (#144)
- Declare the two mirrored rules once, in Rust (#142)
- Give the four files with no spec one each (#141)
- Encrypt the library at rest, behind a passphrase (#135)

### 🐛 Fixed

- Write only the columns an edit moved (#140)
- Compare the query params exhaustively, like the patch table next door (#139)
- Seed the first launch as one write (#138)
- Let a storage failure reach the screen instead of killing the launch (#137)
- Choose the durability rather than inherit it (#136)

### 🧰 Under the hood

- Measure what a query costs as the corpus grows (#143)

## [0.1.4] - 2026-09-16

### ✨ Added

- Measure what the commands cost, and save a baseline (#126)
- Let a space be pinned to the head of the list (#125)
- Leave a filtered canvas in one gesture (#123)
- Say how many notes a search matched, and why each one is there (#112)
- Give a card's body the line the badge row was taking (#111)
- Let an update be silenced, and say it is still there (#100)
- Remember the window's size and position (#99)
- Add Rust, Go, Java, C#, PHP and C to the language list (#96)

### 🔧 Changed

- Let a red E2E leg block the run (#109)

### 🐛 Fixed

- Show a todo list the item a search found it by (#124)
- Keep the tag rail's Manage button out of the row that scrolls (#122)
- Make the e2e suite tell the truth, and fix what it was telling (#101)
- Degrade a bundle from a newer version instead of refusing it whole (#95)
- Fold the accents in search, not just the case (#94)
- Give every text field its text cursor back (#93)
- Make fullscreen actually fill the screen (#92)
- Align the attachments band with the editor's other bands (#90)

### 📖 Documentation

- Say which platforms DevNotes ships for, and stop implying macOS (#110)
- Make the README a front door (#103)

### 🧰 Under the hood

- Keep the comments that say what the code cannot (#128)
- Refilm the README, and drop the screenshot the GIF repeats (#113)
- Give a card title its width back, and plant the pin in the corner (#114)
- Make the e2e suite pass, and fix the data loss it was reporting
- Film the README on a full board (#105)
- Show a note created while its editor was closing (#104)
- Bump the rust-minor group across 1 directory with 8 updates (#91)
- Bump eslint from 9.39.5 to 10.10.0 (#89)
- Bump @eslint/js from 9.39.5 to 10.0.1 (#87)
- Bump png from 0.17.16 to 0.18.1 in /src-tauri (#84)
- Bump the npm-minor group with 15 updates (#86)
- Bump base64 from 0.22.1 to 0.23.1 in /src-tauri (#85)
- Bump toml from 0.9.12+spec-1.1.0 to 1.1.3+spec-1.1.0 in /src-tauri (#83)
- Bump the actions group with 7 updates (#81)
- Review the Rust back-end (#75)

## [0.1.3] - 2026-09-13

### ✨ Added

- Open in the system language when none has been chosen (#53)

### 🐛 Fixed

- Move the titlebar menus to the left (#52)

### 🧰 Under the hood

- Generate the changelog from merged pull requests and their labels (#67)
- Add e2e testing harness (#66)
- Give the front-end tree the shape of the interface (#65)
- The section and the card read their own state (#63)
- The editor overlay reaches for its own stores (#62)
- Delete the contribution registries, each menu owns its actions (#61)
- Describe the application from Cargo.toml, at compile time (#58)
- Size dialogs with CSS custom properties, not inputs (#57)
- Drop the DTO aliases, rename note.dto.ts to note.mapper.ts (#56)
- Merge AppShellComponent into AppComponent (#51)
- Enhance code safety, optimize performance, and improve documentation (#8)

## [0.1.2] - 2026-09-11

### ✨ Added

- **Todo-list notes.** A note is now either a snippet or a checklist: ordered items, ticked from
  the card without opening it, reordered with the pointer or `Alt+↑` / `Alt+↓`.
- **`{{field}}` values are kept.** What you type into a snippet's fields is stored with the note,
  and global variables (Preferences → Variables) propose a value for the whole corpus.
- **Preferences panel.** Theme, density, tray behaviour, start with the system, the quick-paste
  shortcut and copy confirmations, all applied as they are typed.
- **Help in the About menu:** "Nouveautés" (this file), "Prise en main" and "Raccourcis clavier".
- **Sample notes on first launch**, in their own space, to show what a note can carry.

## [0.1.1] - 2026-08-27

### 🐛 Fixed

- Various fixes to note editing and to the test suite.

## [0.1.0] - 2026-07-28

### ✨ Added

- **Notes and spaces.** Spaces to file notes in, with creation, renaming and deletion — deleting a
  space moves its notes rather than dropping them.
- **The canvas.** Sections by age, pinned notes first, full-text search, tag rail, language rail and
  quick filters, all computed by the Rust engine.
- **The editor.** Title, body, language, tags, source, pin, deadline, move to another space.
- **Syntax highlighting** of the body, for thirteen languages.
- **`{{fields}}` in a snippet**, filled before copying.
- **Trash with a 30-day retention**, and `Ctrl+Z` to undo a deletion.
- **Attachments**, dropped on the window or pasted from the clipboard.
- **Import, export and share** as a bundle or as Markdown.
- **Quick-paste palette** on a global shortcut, plus capture and new note.
- **System tray**, translated, with the window filed away on close.
- **Signed application updates**, offered and never installed behind your back.
- **French and English interface.**
