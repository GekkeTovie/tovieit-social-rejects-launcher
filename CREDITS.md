# TovieIT | Social Rejects Launcher — Credits & Inspected Reference Files

This launcher is a clean Rust + macroquad rebuild styled in the warm dark theme of `tovie.it.com`. Visual artwork is rendered procedurally; third-party mascot and Sword Art Offline artwork from the original reference binary were intentionally not copied so the launcher stays cleanly branded for **TovieIT | Social Rejects Launcher**, StillBell, and SocialRejectsSMP.

## Owner-Provided StillBell Artwork (`D:\Downloads`)
- `D:\Downloads\dark-medieval-fantasy-key-art-no.jpg` -> `assets/stillbell-key-art.png` (StillBell Hero Citadel spotlight backdrop)
- `D:\Downloads\dark-medieval-fantasy-emblem-painted-icon.jpg` -> `assets/stillbell-emblem.png` (Circular painted StillBell emblem logo with transparent alpha)
- `D:\Downloads\ultra-wide-dark-medieval-fantasy-panorama.jpg` -> `assets/stillbell-panorama.png` (StillBell Library card banner & Spire hero scene)
- `D:\Downloads\dark-medieval-fantasy-environment-no-people.jpg` -> `assets/stillbell-environment.png` (StillBell Profile modal header & Pier hero scene)

## Reference Launch Mechanics & Runtime Sources Inspected (Read-Only)
- `C:\Users\TovieIT\AppData\Local\Programs\team-offline-launcher\resources\app.asar` (`out/main/engine/minecraftRunner.js`, `out/main/engine/javaManager.js`, `out/main/engine/serverStatus.js`, `out/main/engine/prismMigration.js`, `out/main/services/microsoftAuth.js`, `out/main/services/prismAuthFallback.js`, `out/shared/hardware.js`, `out/shared/crashDoctor.js`, `out/main/index.js`) — inspected to match NeoForge launching, GC JVM presets, SLP server ping, Microsoft OAuth device/refresh flow, and Crash Doctor behavior.
- `C:\Users\TovieIT\AppData\Roaming\PrismLauncher\instances\Aetherfall Combat Testbuild 26.3\instance.cfg` & `mmc-pack.json` — local StillBell (`26.3 Combat Test`) profile configuration (Minecraft `26.3`, NeoForge `26.3.0.115`, LWJGL `3.4.3`, Java 25, `8192 MiB` RAM, `-Daetherfall.headbasis.helmet=true`).
- `C:\Users\TovieIT\AppData\Roaming\PrismLauncher\meta\net.minecraft\26.3.json`, `meta\net.neoforged\26.3.0.115.json`, `meta\org.lwjgl3\3.4.3.json`, and `meta\net.fabricmc.fabric-loader\0.19.5.json` — read at runtime on the owner's computer to launch StillBell and SocialRejectsSMP directly without PrismLauncher.
- `C:\Users\TovieIT\AppData\Roaming\PrismLauncher\libraries\net\neoforged\neoforge\26.3.0.115\neoforge-26.3.0.115-installer.jar` (`version.json`) — NeoForge `26.3.0.115` main class (`net.neoforged.fml.startup.Client`) and required JVM module flags.
