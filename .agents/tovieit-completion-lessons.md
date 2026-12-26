# TovieIT completion lessons

## 2026-12-10 — Linux port of the Social Rejects Launcher

**Trigger:** porting a Windows desktop app (macroquad/miniquad) to Ubuntu, Debian and Arch.

**What to do next time:** test with the *runtime* packages, not only the build packages.
A headless run under `xvfb-run` with `LIBGL_ALWAYS_SOFTWARE=1` exposes three things that
`cargo build` never shows: miniquad needs `libxkbcommon0`/`libxkbcommon` at start, `xvfb-run`
needs `xauth`, and text renders as smears without a font (`fonts-dejavu-core`/`ttf-dejavu`).
Also: `std::fs::copy` keeps the file time on Windows but not on Unix, so any "did this change?"
check that compares timestamps fails forever on Linux — call `File::set_times` after the copy.

**Evidence:** container runs in `packaging/linux/container-check.sh`; commit `da7bb06` with
38 tests green on Ubuntu, Debian 12 and Arch, and one screenshot per distro.

## 2026-12-10 — Custom title bar in macroquad

**Trigger:** drawing your own window chrome in macroquad (frameless window, shifted scene).

**What to do next time:** three macroquad rules cost a build each. (1) `Camera2D::from_display_rect`
gives a y-up scene on the screen, because `set_camera` flips `zoom.y` only when there is no render
target — use `zoom: vec2(2/w, 2/h)` with `target.y = h/2 - offset` for a y-down screen camera.
(2) The camera is applied when the batch is flushed, so a screen-space overlay drawn before
`set_camera` moves with the scene: draw it after `set_default_camera()`. (3) `quad_gl.scissor` is in
window pixels, not world units, so add the scene offset to the clip rect.

**Evidence:** `src/titlebar.rs`; screenshots `%TEMP%\titlebar-4.png` and `titlebar-final.png`;
button test with posted Windows messages (minimize, maximize, restore, double click, close).

## 2026-12-10 — Releasing 0.6.0 on the project's own GitHub

**Trigger:** shipping a launcher release with Windows and Linux assets.

**What to do next time:** push the tag first and let `release.yml` build and publish the Windows
exe, then add the Linux files with `gh release upload` and set the title and notes with
`gh release edit --notes-file`. A manual release made before the tag gets its body overwritten by
the workflow. Also: `sed` on a Windows checkout of `Cargo.toml` keeps a trailing `\r`, so every
script that reads the version needs `| tr -d '\r'` — a stray CR ended up in the asset file names.

**Evidence:** release v0.6.0 (tag and merge commit `750f392`), fix commit `67ada5d`, and the
downloaded assets match their `.sha256` files.

## 2026-12-11 - Launcher: de GitHub-API vervangen door gewone webpagina's (tak fix/update-check-limits)
- Trigger: een update-check schrapt `api.github.com` omdat 60 anonieme verzoeken per uur te weinig zijn, en leest de tag uit de `releases/latest`-doorverwijzing, de notities uit `releases.atom` en de bestanden uit `releases/expanded_assets/<tag>`.
- Wat misging: de webpagina geeft de bestandsmaat afgerond ("16.5 MB"). De downloadcontrole eist `written == size_bytes`, dus een complete download van 17.293.824 B werd afgekeurd tegen 17.301.504 B ("Incomplete Tonebox download"). Zet zo'n maat op 0 (onbekend) en laat de SHA-256 het werk doen, of haal de echte byte-telling uit de download zelf.
- Next time: loop na elke bronwissel de *gebruiken* van elk veld na, niet alleen het veld. Hier waren tag, notities en bestandsnamen goed; alleen de maat had een tweede betekenis (harde controle) die de nieuwe bron niet kon leveren.
- Ook: een mislukte check mag de oude `latest_version` niet als "up to date" tonen. Bewijs met een debug-only `TOVIEIT_NET_SIMULATE=403|offline` en `TOVIEIT_NET_TRACE=1`, en let op verse releases tijdens het werk (hier kwam v0.1.9 op terwijl de opdracht over v0.1.8 ging).

## 2026-12-11 - Launcher 0.6.1: de Linux-build vangen voordat je tagt
- Trigger: een release bouwen waarvan de Windows-`.exe` uit CI komt maar de Linux-bestanden pas later in een container.
- Wat misging: mijn nieuwe `http_get_location` stond achter `#[cfg(windows)]`, dus de import in `release_source.rs` bestond niet op Linux. De Windows-build en `cargo test` op deze pc bleven groen; pas de containerbuild op de server stopte met E0432/E0277, toen de tag al gepusht was. De tag moest daarna verplaatst worden.
- Next time: draai `cargo check --target x86_64-unknown-linux-gnu` (met `rustup target add`) vóór het taggen. Dat kost 15 seconden en dekt de `cfg(not(windows))-tak`, iets wat `cargo build` en `cargo test` op Windows nooit doen.
- Ook: een `pub fn` met een `#[cfg(windows)]`-wrapper en een `#[cfg(not(windows))]`-stub moet je in één keer goed zetten; de stub hoort bij de *raw* functie, niet bij de wrapper, anders verdwijnt de publieke naam op Linux.

## 2026-12-11 - Launcher 0.6.2: de updater-melding op deze pc bewijzen
- Trigger: je moet aantonen dat de geïnstalleerde launcher een nieuwe release ziet, maar de check draait niet en klikken vanaf een achtergrondproces landt niet.
- Oorzaak: `last_update_check_at` staat onder `config` in `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\library.json`; een top-level sleutel zetten doet niets, dus de 3-uursrem blijft dicht en de modal verschijnt nooit. `SetForegroundWindow` uit een achtergrondproces wordt geweigerd, dus de knop "Controleer updates" aanklikken werkt daar ook niet.
- Next time: lees eerst de vorm van `library.json`, zet `config.last_update_check_at` op 0, start met `TOVIEIT_NET_TRACE=1` en bewijs met de trace (`releases/latest -> 302`, `expanded_assets/<tag> -> 200`) plus een PrintWindow-screenshot van de modal (`v0.6.1.2 -> v0.6.2`). Zet daarna de reservekopie van `library.json` terug.
- Ook: `gh release download` overschrijft een bestaand bestand niet en faalt stil als je stderr weggooit; ik las zo de `FileVersion` van een oude exe (0.6.0). Verwijder de doelbestanden eerst en controleer dat de maat bij de release past.
- Verified: release v0.6.2, modal `shots/update-prompt-062.png`, 56 tests, bestandsversie `0.6.2`, `0.6.1.2.3` en `0.6.2-beta` uit drie `VERSION`-waarden.

## 2026-12-12 - Live invoer testen op de draaiende launcher

- **Trigger:** je test scrollen, toetsen of slepen in de gebouwde launcher op deze pc.
- **What happened:** de launcher heeft geen single-instance-slot. Een proces dat na een timeout bleef staan hield `MainWindowHandle` vast, dus de schermafbeelding toonde een tweede venster en de toetsen gingen naar het verkeerde venster. `PostMessage` met `WM_KEYDOWN` (ook met de juiste scancode) kwam niet in de toetsstatus van de app. Een gevraagd venster van 1920x1080 kwam terug als client 1440x755.
- **Next time:** dood eerst elke `tovieit-social-rejects-launcher.exe` en tel de processen. Lees de echte clientmaat (`GetClientRect`) van het venster dat je test voordat je een maat in een verslag zet. Gebruik voor toetsen echte focus-invoer en bewijs het met een schermafbeelding; lukt injecteren niet, zeg dan dat de toets- en sleepbaan niet bewezen is.
- **Check:** deze sessie; wiel-scrollen bewezen met twee schermafbeeldingen (boven en onder), toetsen en slepen niet bewezen.

## 2026-12-15 - Launcher fullscreen-guard (F11) onder Windows

- **Trigger:** je past na `macroquad::miniquad::window::set_fullscreen(...)` of `set_window_size(...)` direct Win32-venstereigenschappen aan (stijl, `SetWindowPos`, frame).
- **Next time:** die miniquad-aanroepen zetten alleen een request in de wachtrij; de echte stijl- en maatwijziging volgt pas in de volgende frame. Doe je eigen stijl-/maatfix daarom vanuit een per-frame hook in de mainloop (`titlebar::maintain_fullscreen_window()`), en wacht tot de queued request zichtbaar is (windowed caption terug / clientmaat terug) voordat je het venster herstelt. Anders lijkt je wijziging één frame te werken en wordt hij daarna overschreven.
- **Evidence:** `src/titlebar.rs` (`toggle_fullscreen`, `guard_fullscreen_window`, `restore_windowed_chrome`) en `src/main.rs`; live meting toonde eerst de guard-stijl direct gevolgd door miniquad `0x94080000`/`exact=True`, en met de per-frame hook bleef `0x94880000 border=True exact=False` staan met herstel naar de opgeslagen vensterpositie.

## 2026-12-15 - Launcher venster: native frame in plaats van eigen titelbalk/fullscreen (PR #21)

- **Trigger:** een launcher krijgt klachten over niet-werkende resize/snap, hover-knoppen of game/HDR-detectie, terwijl hij een eigen Win32-titelbalk of fullscreen-modus gebruikt.
- **Next time:** laat de OS-vensterstijl intact (miniquad `WS_OVERLAPPEDWINDOW` met `WS_CAPTION|WS_MAXIMIZEBOX|WS_THICKFRAME`), strip geen caption en zet geen DWM NC-rendering uit; verwijder fullscreen/F11 volledig in plaats van de WGL-fullscreen te omzeilen. Bewijs het met een externe WM_NCHITTEST/SC_MAXIMIZE-probe: native stijl `0x16CF0000` geeft `HTCAPTION/HTCLOSE/HTMAXBUTTON` en herstelt de normale rect; de oude eigen titelbalk (`0x960E0000`) gaf overal `HTCLIENT`, geen maximizebox en een maximized rect van 3454x1454.
- **Check:** `src/window.rs`, `src/report.rs`, live A/B op Windows (102 tests, Linux `cargo check`) en vensterplaatsing in `library.json`.

## 2026-12-16 - Launcher native caption: donkere titelbalk zonder custom frame

- **Trigger:** na het vervangen van een custom titelbalk door het native OS-frame lijken de min/max/close-knoppen weg of staan ze los van een donkere app, terwijl de stijl `WS_OVERLAPPEDWINDOW` blijft.
- **Next time:** maak eerst een schermafbeelding van het hele venster (inclusief non-client) en lees de echte `launcher.log`/config, niet alleen de client-screenshot; check daarna of de native captionknoppen aanwezig en hit-testbaar zijn. Houd het native frame en kleur de caption via `DwmSetWindowAttribute` (`DWMWA_USE_IMMERSIVE_DARK_MODE` 20 met fallback 19 voor Win10 1809-1909, plus Win11 caption/text/borderkleuren uit `theme::palette`) in plaats van een nieuw custom frame te bouwen. Zet op Linux `linux_wm_class` gelijk aan `StartupWMClass` uit de desktop-entry. Test met de echte hit-test-scan (HTMINBUTTON/HTMAXBUTTON/HTCLOSE), SC_*-acties, plaatsing, HDR en Game Mode.
- **Check:** `src/window.rs` (`style_native_caption`, `colorref_over`), `src/main.rs` (`linux_wm_class`), screenshots van heel venster normaal en gemaximaliseerd, 103 tests, Linux cross-check.

## 2026-12-17 - Launcher 0.6.19: Linux-assets bouwen voor de release

- **Trigger:** een launcher-release heeft naast de CI-`.exe` ook Linux-assets nodig (`.tar.gz`, `.deb`, `.pkg.tar.zst` met `.sha256`).
- **Next time:** bouw ze in de `ubuntu:24.04`- en `sbl-arch`-containers op de server. Roep de scripts in een verse clone aan met `sh packaging/linux/build-tarball.sh` en `sh packaging/linux/build-deb.sh`: ze staan in git als `100644` en hebben geen executable-bit. Installeer in de Arch-container eerst `fakeroot` en `debugedit` (`pacman -Sy`), maak een niet-root gebruiker aan en draai `makepkg --nodeps`; zonder `debugedit` stopt makepkg. De `.sha256` van tarball en deb noemt het pad `dist/...`; controleer de hash daarom met `sha256sum` en `grep` (of vanuit de repo-root) in plaats van `sha256sum -c` in `dist/`. Ruim de root-owned buildmap daarna op via een container (`alpine` met `/tmp` gemount).
- **Check:** release v0.6.19 met 8 assets `uploaded`; tar.gz-, deb- en pkg-hashes klopten tegen hun `.sha256` en de GitHub-digests; Windows 103 tests, Linux 99 tests, `cargo check --target x86_64-unknown-linux-gnu` exit 0.

## 2026-12-17 - Launcher 0.6.20: custom titelbalk in normaal venster en externe startplaatsing

- **Trigger:** een launcher krijgt een eigen titelbalk binnen een normaal Windows-venster, of een herstart herstelt niet de opgeslagen positie/maat.
- **Next time:** houd de native stijlen (`WS_CAPTION|WS_MAXIMIZEBOX|WS_MINIMIZEBOX|WS_THICKFRAME|WS_SYSMENU`, geen popup/fullscreen), verberg alleen de caption met `WM_NCCALCSIZE` en laat `WM_NCHITTEST` de native caption-/randcodes teruggeven; teken de balk in de client en test met echte muisbewegingen (knoppen, hover, slepen, Snap). Let op: miniquad toont eerst zijn native creation-rect op een `CW_USEDEFAULT`-positie die onder de taakbalk kan vallen; een externe vensterbeheerder (op deze pc WacOS/FancyZones) stuurt later een `SWP_ASYNCWINDOWPOS` terug naar die creation-maat, waardoor de herstelde plaatsing soms pas seconden later springt. Herstel de gewenste plaatsing met een korte startup-guard die alleen de creation-vorm herkent, sla die transient niet op en test meerdere starts achter elkaar omdat de `CW_USEDEFAULT`-offset per start varieert.
- **Check:** `src/window.rs` (`maintain_startup_placement`), `src/titlebar.rs`, live metingen met HDR aan/uit en Game Mode aan/uit, herhaalde startmetingen (normaal en gemaximaliseerd), 108 Windows-tests en 104 Linux-tests, release v0.6.20 met 8 assets.

## 2026-12-18 - Launcher 0.6.20: oude cleanup-refactor op nieuwere main cherry-picken

- **Trigger:** je cherry-pickt een refactorcommit van een oudere cleanupbranch op een bestand dat sindsdien nieuwe code kreeg (zoals `src/ui.rs` met `c78a297`).
- **Next time:** git kan de call-sites van de oude commit auto-mergen terwijl nieuwere code nog de verwijderde helper noemt (`point_in_rect` bleef in `manual_toast_click`). Grep na de cherry-pick op elke verwijderde helpernaam en draai direct `cargo check`; split-refactors van sterk uiteengelopen bestanden (`38ca713`, `01e44ad`) niet blind cherry-picken maar als open punt laten.
- **Check:** `c78a297`/`5ad60ef`, `cargo check` exit 0 na vervanging van de laatste drie `point_in_rect`-aanroepen; 122 tests groen.

## 2026-12-18 - Launcher 0.6.21: Linux-assets en tray-verificatie

- **Trigger:** je maakt een launcher-release en bouwt de Linux-assets (.tar.gz, .deb, .pkg.tar.zst) op de VPS, of je controleert of de tray-icoon echt bestaat.
- **Wat er mis ging:** `sbl-ubuntu` heeft geen compiler (`rustc` of `cc`), en een eerdere `docker run` als root liet `/tmp/launcher-0621/target` root-owned achter waardoor de host-build faalde met `Permission denied` op `.cargo-build-lock`. De PowerShell-probe `FindWindow('TovieITLauncherTray', $null)` gaf `False` terwijl de tray wel liep; met `[IntPtr]::Zero` als titel gaf hij `True`.
- **Volgende keer:** bouw de Linux-binary op de VPS-host zelf (Ubuntu 24.04 met `$HOME/.cargo/bin` en gcc) via `sh packaging/linux/build-tarball.sh && sh packaging/linux/build-deb.sh` nadat je een root-owned `target`/`dist` eerst in een alpine-container hebt verwijderd. Voor Arch kopieer je de tarball naar `packaging/linux` als `${pkgname}-${pkgver}.tar.gz` (zonder `-linux-x86_64`), installeer je in `sbl-arch` `fakeroot` en `debugedit` en draai je `makepkg --nodeps --noconfirm` als niet-root gebruiker via `runuser`. Controleer daarna elke `.sha256` tegen de download en verwijder de server-temp met een alpine-container. Voor een verborgen tray-venster in PowerShell: geef `[IntPtr]::Zero` mee als titel en test ook dat het venster na nette afsluiting weg is.
- **Bewijs:** release v0.6.21 met 8 assets (exe + 3 Linux-pakketten + 4 `.sha256`), alle hashes klopten lokaal; Windows-exe download gaf SHA-256 gelijk aan het asset, `FileVersion 0.6.21` en `--linux-check` toonde `0.6.21`; tray-probe: `alive=True tray=True close=True exit=0 trayAfterGone=True`.

## 2026-12-19 - Launcher venster: Snap-herstel en restore-bounds

- **Trigger:** een normaal Windows-venster moet maximaliseren en herstellen, en op deze pc landt Snap naar de bovenrand via WacOS/FancyZones als een normale werkgebied-grootte zonder `WS_MAXIMIZE`.
- **Next time:** roep `SetWindowPlacement` nooit direct aan vanuit `WM_WINDOWPOSCHANGED`; tijdens `ShowWindow(SW_RESTORE)` kan dat bericht komen terwijl de stijl al normaal is maar de buitenrect nog de gemaximaliseerde maat heeft, waardoor je het venster direct weer maximaliseert. Stel de plaatsingssync uit met een posted bericht (`PostMessageW` + coalesce-vlag), herken een Snap aan een normale rect die het werkgebied vult maar niet boven/links buiten het werkgebied steekt, en bewaar de normale rect van vóór een sleep (`WM_ENTERSIZEMOVE`/`WM_EXITSIZEMOVE`) omdat een Snap soms pas na loslaten van de muis wordt toegepast. Test daarna alle paden met echte invoer: knop, dubbelklik, Win+pijlen, slepen naar de bovenrand, rand-sleep onder de minimummaat en een start met `maximized: true`.
- **Check:** `src/window.rs` (`sync_placement`, `queue_sync_placement`, `fills_work_area`, `WM_ENTERSIZEMOVE`), `library.json` en `launcher.log` met `outer=`, `client=` en `maximized=`; release-build live getest, 126 tests en Linux cross-check groen.

## 2026-12-26 - Oude PR met testfixture op nieuwere main testen

- **Trigger:** een open PR met een test-only feature (zoals de StillBell-upgradefixture) wordt opnieuw beoordeeld terwijl main intussen beveiliging of opstartregels wijzigde.
- **Wat misging:** na de rebase op main faalde de fixture zonder duidelijke melding. De kandidaat werd stil gestopt door de nieuwe single-instance-mutex (de launcher draaide al), en daarna weigerde de HTTPS-only client (0.6.17) de loopback-HTTP-fixture. De fixture gebruikte voor de manifestcheck en de blobdownload andere paden (`http_request_stillbell_text` en rechtstreeks `http_download_stillbell_file`).
- **Volgende keer:** draai de fixture eerst met een draaiende launcher en kijk in `crash.log` in de fixturemap; laat test-only uitzonderingen alleen gelden achter de featureflag (`#[cfg(feature = "...")]`) en test zowel de gewone build als de featurebuild. Bewijs met de volledige fixture (`-Mode Prepare` en `-Mode Verify`) en de gewone tests.
- **Check:** PR #2 lokaal gerebased op `main` (`407f2df`, fix `31577aa`); `cargo test` 133 groen, Linux cross-check en releasebuild groen, fixture `-Mode Verify` groen met de launcher open (interruption, swap, alleen gewijzigde Core en behoud van profiel/access/saves).
