#!/usr/bin/env bash
set -euo pipefail

usage() {
    cat <<'EOF'
NetBerry Slint prerequisites (Debian / Raspberry Pi OS 64-bit)

Usage: bash scripts/setup.sh --help | --check | --runtime [--build] | --build
  --help     Show this help.
  --check    Check runtime and build prerequisites, offline and without writes.
             Exit 1 if any prerequisite is missing.
  --runtime  Install X11/software-renderer runtime packages through sudo apt-get.
  --build    Install native build prerequisites through sudo apt-get.
             Rust is installed separately by your normal user; see instructions.

Supported: aarch64 Raspberry Pi; amd64 accepted for development.
The script does not enable services, configure Tailscale, or change connections.
APT may start services as part of package installation; installing the NetworkManager
editor may pull in NetworkManager and affect network management on an existing host.
Review the package plan shown by APT before accepting it.
EOF
}

runtime_packages=(
    libfontconfig1 libxkbcommon0 libx11-6 libx11-xcb1 libxcb1
    libxcb-shape0 libxcb-xfixes0 libxrandr2 libxi6 libxcursor1 libxinerama1
    fonts-dejavu-core xwayland iproute2 network-manager network-manager-gnome xterm
)
build_packages=(build-essential pkg-config libfontconfig1-dev libxkbcommon-dev curl ca-certificates)
check=false
runtime=false
build=false
[[ $# -gt 0 ]] || { usage; exit 2; }
for arg in "$@"; do
    case "$arg" in
        --help|-h) usage; exit 0 ;;
        --check) check=true ;;
        --runtime) runtime=true ;;
        --build) build=true ;;
        *) printf 'Unknown option: %s\n' "$arg" >&2; usage >&2; exit 2 ;;
    esac
done
if $check && { $runtime || $build; }; then
    echo '--check cannot be combined with installation modes.' >&2
    exit 2
fi

[[ -r /etc/os-release ]] || { echo 'Missing /etc/os-release.' >&2; exit 1; }
# OS metadata is supplied by the local operating system.
. /etc/os-release
case "${ID:-}" in
    debian|raspbian) ;;
    *)
        if [[ " ${ID_LIKE:-} " != *' debian '* ]]; then
            echo 'This script requires Debian or a Debian-derived Raspberry Pi OS.' >&2
            exit 1
        fi
        ;;
esac
case "$(uname -m)" in
    aarch64) ;;
    x86_64) echo 'Warning: amd64 development host; this does not validate Raspberry Pi hardware.' >&2 ;;
    *) echo 'A 64-bit aarch64 or amd64 system is required.' >&2; exit 1 ;;
esac
command -v dpkg-query >/dev/null || { echo 'dpkg-query is required.' >&2; exit 1; }
case "$(dpkg --print-architecture)" in
    arm64|amd64) ;;
    *) echo 'A 64-bit arm64 or amd64 Debian userland is required.' >&2; exit 1 ;;
esac

rust_instructions() {
    cat <<'EOF'
Rust must be installed as your normal user, separately from sudo/apt:
  rustup_script=$(mktemp)
  curl --proto '=https' --tlsv1.2 -fSLo "$rustup_script" https://sh.rustup.rs
  less "$rustup_script"
  sh "$rustup_script" --profile minimal --default-toolchain stable
  rm -- "$rustup_script"
  . "$HOME/.cargo/env"
Download and inspect the official rustup installer before running it.
Never run rustup using sudo or as root. Then rerun --check.
EOF
}

if $check; then
    missing=0
    for package in "${runtime_packages[@]}" "${build_packages[@]}"; do
        if [[ "$(dpkg-query -W -f='${Status}' "$package" 2>/dev/null || true)" != 'install ok installed' ]]; then
            printf 'Missing package: %s\n' "$package"
            missing=1
        fi
    done
    for cmd in ip nmcli nm-connection-editor xterm Xwayland cc make pkg-config curl rustc cargo; do
        if ! command -v "$cmd" >/dev/null 2>&1; then
            printf 'Missing command: %s\n' "$cmd"
            missing=1
        fi
    done
    if (( missing )); then
        echo 'Install missing runtime/build packages using the corresponding mode.'
        if ! command -v cargo >/dev/null || ! command -v rustc >/dev/null; then
            rust_instructions
        fi
        exit 1
    fi
    echo 'Runtime and build prerequisites are present (package/command check only).'
    exit 0
fi

if (( EUID == 0 )); then
    echo 'Run this script as your normal user; it invokes sudo only for APT.' >&2
    exit 1
fi
command -v sudo >/dev/null || { echo 'sudo is required for installation.' >&2; exit 1; }
packages=()
if $runtime; then
    echo 'APT may install/start NetworkManager as a dependency of its connection editor.'
    echo 'Review the APT plan carefully on a remotely connected or already configured host.'
    packages+=("${runtime_packages[@]}")
fi
$build && packages+=("${build_packages[@]}")
sudo apt-get update
sudo apt-get install --no-install-recommends "${packages[@]}"
if $build && { ! command -v rustc >/dev/null || ! command -v cargo >/dev/null; }; then
    rust_instructions
fi
echo 'APT prerequisites installed. Run --check to check runtime and build prerequisites.'
