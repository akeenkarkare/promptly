#!/usr/bin/env bash
# Install system dependencies needed to build Promptly on Linux.
# Tested on Ubuntu 22.04 / 24.04 and Debian 12.
set -euo pipefail

if ! command -v apt-get >/dev/null 2>&1; then
  echo "This script supports Debian/Ubuntu (apt-get). For other distros, install:"
  echo "  webkit2gtk-4.1, appindicator3, librsvg2, patchelf,"
  echo "  pipewire 0.3, libpulse, alsa, libdbus-1 (development headers)"
  exit 1
fi

sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libappindicator3-dev \
  librsvg2-dev \
  patchelf \
  libpipewire-0.3-dev \
  libpulse-dev \
  libasound2-dev \
  libdbus-1-dev \
  build-essential \
  pkg-config

echo
echo "Done. You can now run:  cd apps/desktop && npm install && npm run tauri dev"
