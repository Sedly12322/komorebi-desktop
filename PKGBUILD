# Maintainer: Sedly12322 <d.sedlar41@gmail.com>
pkgname=komorebi-desktop-git
_pkgname=komorebi-desktop
pkgver=3.0.1.r1.g0000000
pkgrel=1
pkgdesc="Fast Rust wallpaper & avatar browser (Wallhaven, MoeWalls, osu!, pfps.gg) for Linux & Hyprland"
arch=('x86_64')
url="https://github.com/Sedly12322/komorebi-desktop"
license=('MIT')
depends=(
    'gtk3'
    'libxkbcommon'
    'wayland'
    'libglvnd'
)
makedepends=(
    'git'
    'cargo'
    'pkgconf'
)
optdepends=(
    'libnotify: Desktop notifications'
    'quickshell: Wallpaper engine for Hyprland (supports video wallpapers)'
    'ffmpeg: Video preview thumbnails'
    'mpvpaper: Wayland video wallpaper player'
    'awww: Modern Wayland wallpaper daemon'
    'swww: Wayland wallpaper daemon'
    'feh: X11 wallpaper setter'
)
provides=("$_pkgname" "wallhaven-desktop" "wallhaven-desktop-git")
conflicts=("$_pkgname" "wallhaven-desktop")
source=("git+https://github.com/Sedly12322/komorebi-desktop.git#branch=rust-rewrite")
sha256sums=('SKIP')

pkgver() {
    cd "$srcdir/$_pkgname"
    printf "3.0.1.r%s.g%s" "$(git rev-list --count HEAD)" "$(git rev-parse --short HEAD)"
}

prepare() {
    cd "$srcdir/$_pkgname"
    export RUSTUP_TOOLCHAIN=stable
    cargo fetch --locked --target "$(rustc -vV | sed -n 's/host: //p')"
}

build() {
    cd "$srcdir/$_pkgname"
    export RUSTUP_TOOLCHAIN=stable
    export CARGO_TARGET_DIR=target
    cargo build --frozen --release
}

package() {
    cd "$srcdir/$_pkgname"
    install -Dm755 "target/release/komorebi-desktop" "$pkgdir/usr/bin/komorebi-desktop"
    ln -s komorebi-desktop "$pkgdir/usr/bin/komorebi"
    ln -s komorebi-desktop "$pkgdir/usr/bin/wallhaven-desktop"

    # Desktop shortcut
    install -Dm644 komorebi.desktop "$pkgdir/usr/share/applications/komorebi.desktop"
    ln -s komorebi.desktop "$pkgdir/usr/share/applications/wallhaven-desktop.desktop"

    # Application icon
    install -Dm644 assets/icon.png "$pkgdir/usr/share/icons/hicolor/256x256/apps/komorebi.png"
    ln -s komorebi.png "$pkgdir/usr/share/icons/hicolor/256x256/apps/komorebi-desktop.png"
    ln -s komorebi.png "$pkgdir/usr/share/icons/hicolor/256x256/apps/wallhaven-desktop.png"

    # License
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
