TovieIT | Social Rejects Launcher for Linux
===========================================

Install for the current user (no root):

    ./install.sh

That puts the launcher in ~/.local/bin, the menu entry in
~/.local/share/applications and the news/logo assets in
~/.local/share/TovieITSocialRejectsLauncher/.

Check the system first:

    ./tovieit-social-rejects-launcher --linux-check

It prints the distro, the folders it uses and which libraries are missing.

System wide install (needs root):

    sudo PREFIX=/usr/local ./install.sh

Runtime packages:
  Debian/Ubuntu: libgl1 libx11-6 libxi6 libxkbcommon0 libasound2 (Ubuntu 24.04: libasound2t64)
                 xdg-utils fonts-dejavu-core
  Arch:          mesa libx11 libxi libxkbcommon alsa-lib xdg-utils ttf-dejavu

Game data and settings:
  ~/.local/share/TovieITSocialRejectsLauncher   game files, runtime, news assets
  ~/.config/TovieITSocialRejectsLauncher        library.json (settings, language)
