#!/usr/bin/env bash
#
# setup-linux.sh — install everything needed to build and run Buwiz Forms on Linux.
#
# Supported package managers / distro families:
#   apt     Debian, Ubuntu, Linux Mint, Pop!_OS, ...
#   dnf     Fedora, RHEL, CentOS Stream, Rocky, Alma, ...
#   pacman  Arch, Manjaro, EndeavourOS, ...
#   zypper  openSUSE Tumbleweed / Leap
#
# What it installs:
#   - Build tools (cc/make, pkg-config, perl — openssl-src compiles from source)
#   - GPUI windowing/graphics/audio dev libraries (X11, XCB, Wayland, Vulkan,
#     xkbcommon, ALSA, udev, fontconfig, freetype, polkit)
#   - GTK 3 + WebKitGTK 4.1 (bundled offline HTML preview / print / PDF export)
#   - Noto fonts — the app renders every glyph through 'Noto Sans'; without it
#     the window is a blank white frame (cosmic_text finds no family)
#   - OpenSSL headers, mesa Vulkan drivers, libxdo, appindicator, librsvg,
#     patchelf (packaging), Xvfb (headless GTK tests), python3
#   - Rust toolchain via rustup (if cargo is missing)
#   - `just` command runner (distro package when available, else cargo install)
#   - gpui-agent CLI — drives the app over 127.0.0.1 when the binary is built
#     `--features agent` and launched with GPUI_AGENT=1. Installed at the exact
#     CLI pin in scripts/impeccable.pin, so recipes and protocol versions never drift apart.
#   - impeccable CLI (verification tooling) and the impeccable-rust agent skill
#     in .agents/skills/impeccable-rust/ (git-ignored, so downloaded), both at
#     the versions scripts/impeccable.pin holds (see scripts/setup-impeccable.sh)
#
# Usage:
#   scripts/setup-linux.sh              # install everything
#   scripts/setup-linux.sh --check      # verify only, install nothing
#   scripts/setup-linux.sh --extras     # also install cargo-audit/outdated/machete
#   scripts/setup-linux.sh --no-agent   # skip installing the gpui-agent CLI
#   scripts/setup-linux.sh --compositor # also install xcompmgr and autostart it
#   scripts/setup-linux.sh --no-impeccable  # skip the impeccable CLI and skill
#
# --compositor is for X11 sessions whose window manager does not composite
# (KWin/Xfwm with compositing off, Openbox, VMs). The app then falls back to
# server-side decorations; with xcompmgr it keeps its own frame and shadow.
# NSH app and Android toolchain: scripts/setup-linux-nsh.sh.
#
set -euo pipefail

CHECK_ONLY=0
WITH_EXTRAS=0
WITH_AGENT=1
WITH_COMPOSITOR=0
WITH_IMPECCABLE=1
for arg in "$@"; do
    case "$arg" in
        --check)    CHECK_ONLY=1 ;;
        --extras)   WITH_EXTRAS=1 ;;
        --no-agent) WITH_AGENT=0 ;;
        --compositor) WITH_COMPOSITOR=1 ;;
        --no-impeccable) WITH_IMPECCABLE=0 ;;
        -h|--help)
            sed -n '2,41p' "$0"
            exit 0
            ;;
        *) echo "Unknown option: $arg (see --help)" >&2; exit 2 ;;
    esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

log()  { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }
# shellcheck source=scripts/lib/prebuilt.sh
. "$SCRIPT_DIR/lib/prebuilt.sh"
# shellcheck source=scripts/setup-impeccable.sh
. "$SCRIPT_DIR/setup-impeccable.sh"

SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    command -v sudo >/dev/null 2>&1 || die "not root and sudo is not installed"
    SUDO="sudo"
fi

# ---------------------------------------------------------------------------
# Detect the package manager
# ---------------------------------------------------------------------------
PM=""
for candidate in apt-get dnf pacman zypper; do
    if command -v "$candidate" >/dev/null 2>&1; then
        PM="$candidate"
        break
    fi
done
[ -n "$PM" ] || die "no supported package manager found (apt/dnf/pacman/zypper)"

DISTRO_ID="$(. /etc/os-release 2>/dev/null && echo "${ID:-unknown}")"
log "Detected package manager: $PM (distro: $DISTRO_ID)"

# ---------------------------------------------------------------------------
# Package name helpers — package names differ per distro, and some libraries
# (WebKitGTK above all) moved API versions across releases.
# ---------------------------------------------------------------------------
pkg_exists() {  # pkg_exists <package>
    case "$PM" in
        apt-get) apt-cache show "$1" >/dev/null 2>&1 ;;
        dnf)     dnf info "$1" >/dev/null 2>&1 ;;
        pacman)  pacman -Si "$1" >/dev/null 2>&1 ;;
        zypper)  zypper info "$1" >/dev/null 2>&1 ;;
    esac
}

pick_pkg() {  # pick_pkg <candidate...> → first candidate that exists
    local p
    for p in "$@"; do
        if pkg_exists "$p"; then
            echo "$p"
            return 0
        fi
    done
    warn "none of these packages exist: $* — skipping"
    return 0
}

# ---------------------------------------------------------------------------
# Dependency lists per package manager
# ---------------------------------------------------------------------------
pkgs_apt() {
    echo "
        build-essential curl git pkg-config perl python3
        libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev
        libxcb-xfixes0-dev libxkbcommon-dev libxkbcommon-x11-dev
        libwayland-dev libwayland-client0 libasound2-dev libudev-dev
        libvulkan-dev libfontconfig1-dev libfreetype-dev libssl-dev
        libpolkit-gobject-1-dev libgtk-3-dev libxdo-dev
        mesa-vulkan-drivers $(pick_pkg libayatana-appindicator3-dev libappindicator3-dev) librsvg2-dev
        patchelf xvfb fonts-noto-core fonts-noto-color-emoji
        $(pick_pkg libwebkit2gtk-4.1-dev libwebkit2gtk-4.0-dev)
    "
}

pkgs_dnf() {
    echo "
        gcc gcc-c++ make curl git pkgconf-pkg-config perl python3
        libX11-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel
        wayland-devel alsa-lib-devel systemd-devel vulkan-devel
        fontconfig-devel freetype-devel openssl-devel polkit-devel
        gtk3-devel libxdo-devel mesa-vulkan-drivers
        libappindicator-gtk3-devel libayatana-appindicator-gtk3-devel librsvg2-devel patchelf
        xorg-x11-server-Xvfb google-noto-sans-fonts
        google-noto-emoji-color-fonts
        $(pick_pkg webkit2gtk4.1-devel webkit2gtk4.0-devel)
    "
}

pkgs_pacman() {
    echo "
        base-devel curl git pkgconf python3
        libx11 libxcb libxkbcommon libxkbcommon-x11 wayland
        alsa-lib systemd-libs vulkan-headers vulkan-icd-loader
        fontconfig freetype2 openssl polkit gtk3 xdotool
        mesa vulkan-swrast libappindicator-gtk3 libayatana-appindicator librsvg patchelf
        xorg-server-xvfb noto-fonts noto-fonts-emoji
        $(pick_pkg webkit2gtk-4.1 webkit2gtk)
    "
}

pkgs_zypper() {
    echo "
        gcc gcc-c++ make curl git pkg-config perl python3
        libX11-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel
        wayland-devel alsa-devel libudev-devel vulkan-devel libvulkan1
        fontconfig-devel freetype2-devel libopenssl-devel polkit-devel
        gtk3-devel libxdo-devel Mesa
        libappindicator3-devel libayatana-appindicator3-devel librsvg-devel patchelf xorg-x11-Xvfb
        $(pick_pkg noto-sans-fonts) $(pick_pkg google-noto-coloremoji-fonts)
        $(pick_pkg webkit2gtk4-devel webkit2gtk3-devel)
    "
}

# Refresh package metadata before resolving candidate names — apt-cache knows
# nothing until `apt-get update` has run at least once.
refresh_metadata() {
    case "$PM" in
        apt-get) $SUDO apt-get update ;;
        dnf)     $SUDO dnf check-update >/dev/null 2>&1 || true ;;
        pacman)  $SUDO pacman -Sy --noconfirm ;;
        zypper)  $SUDO zypper --non-interactive refresh ;;
    esac
}

install_pkgs() {
    local list="$1"
    # shellcheck disable=SC2086
    case "$PM" in
        apt-get)
            $SUDO apt-get install -y $list
            ;;
        dnf)
            $SUDO dnf install -y $list
            ;;
        pacman)
            $SUDO pacman -Sy --needed --noconfirm $list
            ;;
        zypper)
            $SUDO zypper --non-interactive install --no-recommends $list
            ;;
    esac
}

# ---------------------------------------------------------------------------
# just — prefer the distro package, fall back to cargo install
# ---------------------------------------------------------------------------
install_just() {
    if command -v just >/dev/null 2>&1; then
        log "just already installed: $(just --version)"
        return 0
    fi
    local candidate=""
    case "$PM" in
        apt-get) candidate="$(pick_pkg just)" ;;
        dnf)     candidate="$(pick_pkg just)" ;;
        pacman)  candidate="$(pick_pkg just)" ;;
        zypper)  candidate="$(pick_pkg just)" ;;
    esac
    if [ -n "$candidate" ]; then
        install_pkgs "$candidate"
    fi
    if ! command -v just >/dev/null 2>&1; then
        log "Installing just via cargo"
        cargo install just --version =1.45.0
    fi
}

# ---------------------------------------------------------------------------
# rustup — needed before cargo install works
# ---------------------------------------------------------------------------
install_rust() {
    if command -v cargo >/dev/null 2>&1; then
        log "Rust already installed: $(cargo --version)"
        return 0
    fi
    log "Installing Rust via rustup"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
    # rust-toolchain.toml pins components (clippy, rustfmt); a no-op sync
    # inside the repo pulls them if the default profile skipped them.
}

# ---------------------------------------------------------------------------
# gpui-agent — the client half of the agent control plane. The library pin in
# Cargo.toml is the protocol floor, while the recipes can need a newer CLI; the
# exact CLI version therefore lives in scripts/impeccable.pin with the other
# tool pins. A missing pin is an error.
# ---------------------------------------------------------------------------
install_gpui_agent() {
    local version
    version="$(prebuilt_pin GPUI_AGENT_CLI_VERSION)"
    [ -n "$version" ] || die "GPUI_AGENT_CLI_VERSION not found in scripts/impeccable.pin"
    log "Installing gpui-agent CLI $version (pinned in scripts/impeccable.pin)"
    install_pinned_tool gpui-agent-cli "$version"
}

# ---------------------------------------------------------------------------
# xcompmgr — a minimal X11 compositing manager. Without one, GPUI's
# transparent client-decoration shadow has nothing to blend it; the app then
# asks the window manager for a frame instead. Autostarted for the next login
# and started now when an X display is up.
# ---------------------------------------------------------------------------
install_compositor() {
    install_pkgs xcompmgr
    local autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
    mkdir -p "$autostart"
    printf '[Desktop Entry]\nType=Application\nName=xcompmgr\nExec=xcompmgr\nX-KDE-autostart-phase=1\n' \
        > "$autostart/xcompmgr.desktop"
    if [ -n "${DISPLAY:-}" ] && ! pgrep -x xcompmgr >/dev/null 2>&1; then
        log "Starting xcompmgr on $DISPLAY"
        (setsid xcompmgr >/dev/null 2>&1 &)
    fi
}

# ---------------------------------------------------------------------------
# --check mode: verify the toolchain end to end
# ---------------------------------------------------------------------------
check() {
    local ok=1
    local tools="cargo rustc just python3 pkg-config perl cc"
    for tool in $tools; do
        if command -v "$tool" >/dev/null 2>&1; then
            printf '  %-10s %s\n' "$tool" "$("$tool" --version 2>/dev/null | head -1)"
        else
            printf '  %-10s MISSING\n' "$tool"
            ok=0
        fi
    done
    if [ "$WITH_AGENT" -eq 1 ]; then
        local gpui_pin
        gpui_pin="$(prebuilt_pin GPUI_AGENT_CLI_VERSION)"
        if ! prebuilt_report_pinned gpui-agent gpui-agent-cli gpui-agent "$gpui_pin"; then
            ok=0
        fi
    fi
    for mod in "webkit2gtk-4.1" "gtk+-3.0" "xkbcommon" "wayland-client" "alsa" "vulkan"; do
        if pkg-config --exists "$mod" 2>/dev/null; then
            printf '  %-18s %s\n' "pkg:$mod" "$(pkg-config --modversion "$mod")"
        else
            printf '  %-18s MISSING\n' "pkg:$mod"
            ok=0
        fi
    done
    if fc-match "Noto Sans" 2>/dev/null | grep -qi noto; then
        printf '  %-18s %s\n' "font:Noto Sans" "$(fc-match 'Noto Sans' --format '%{family}')"
    else
        printf '  %-18s MISSING (app window renders blank without it)\n' "font:Noto Sans"
        ok=0
    fi
    if [ "$WITH_IMPECCABLE" -eq 1 ]; then
        check_impeccable 18 || ok=0
    fi
    [ "$ok" -eq 1 ] && log "All required tooling present" || warn "Missing pieces — run scripts/setup-linux.sh"
    return $((1 - ok))
}

# ---------------------------------------------------------------------------
main() {
    if [ "$CHECK_ONLY" -eq 1 ]; then
        check
        exit $?
    fi

    refresh_metadata

    local pkgs
    case "$PM" in
        apt-get) pkgs="$(pkgs_apt)" ;;
        dnf)     pkgs="$(pkgs_dnf)" ;;
        pacman)  pkgs="$(pkgs_pacman)" ;;
        zypper)  pkgs="$(pkgs_zypper)" ;;
    esac
    log "Installing system packages"
    install_pkgs "$pkgs"

    install_rust
    install_just
    if [ "$WITH_AGENT" -eq 1 ]; then
        install_gpui_agent
    fi
    if [ "$WITH_IMPECCABLE" -eq 1 ]; then
        install_impeccable
        install_impeccable_skill
    fi

    log "Installing git commit-message hooks"
    if ! python3 "$SCRIPT_DIR/install_git_hooks.py" "$REPO_ROOT"; then
        warn "git hook install failed; continuing without repository commit-message hooks"
    fi

    if [ "$WITH_COMPOSITOR" -eq 1 ]; then
        log "Installing xcompmgr"
        install_compositor
    fi

    if [ "$WITH_EXTRAS" -eq 1 ]; then
        log "Installing optional developer tools"
        cargo install cargo-audit --version =0.22.1
        cargo install cargo-outdated --version =0.19.0
        cargo install cargo-machete --version =0.9.2
    fi

    # Freeze-inventory / stamp CI scripts expect Python 3.13; warn if older.
    local pyver
    pyver="$(python3 -c 'import sys; print("%d.%d" % sys.version_info[:2])')"
    if [ "$(python3 -c 'import sys; print(sys.version_info < (3, 13))')" = "True" ]; then
        warn "python3 is $pyver; freeze/stamp CI scripts expect 3.13 (fine for just run/check/test)"
    fi

    log "Verifying toolchain"
    check

    cat <<'EOF'

Done. Next steps:

    just run      # build + launch the desktop app (dev-tools feature)
    just check    # fmt + cargo check + clippy
    just test     # workspace tests (GTK print tests need a display or xvfb)

Headless machine? Run tests under the virtual framebuffer:

    xvfb-run -a just test

Blank white window on a VM / software GPU? llvmpipe's Vulkan path can
present stale frames — force the Gl backend by hiding the Vulkan ICD:

    VK_ICD_FILENAMES=/dev/null just run

Drive the app with gpui-agent (build the agent feature in, enable the host
with GPUI_AGENT=1, then talk to it with the CLI):

    cargo build --locked -p bir-cli
    GPUI_AGENT=1 GPUI_AGENT_TOKEN=dev-secret ./target/debug/bir serve &
    GPUI_AGENT_TOKEN=dev-secret gpui-agent hello
    GPUI_AGENT_TOKEN=dev-secret gpui-agent snapshot --pretty

EOF
}

main
