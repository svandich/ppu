# Maintainer: your name <you@example.com>
#
# Builds ppu directly from this repository checkout (no source tarball
# yet). Run from the repo root:
#   makepkg -si
pkgname=ppu
pkgver=0.1.1
pkgrel=1
pkgdesc="Ping Pong URLs - route links and app-scheme URIs to the right browser or app"
arch=('x86_64')
url="https://github.com/svandich/ppu"
license=('MIT OR Apache-2.0')
depends=('gcc-libs' 'glibc' 'xdg-utils')
makedepends=('cargo')
source=()
sha256sums=()

build() {
  cd "$startdir"
  cargo build --release --locked
}

package() {
  cd "$startdir"
  install -Dm755 target/release/ppu "$pkgdir/usr/bin/ppu"
  install -Dm644 packaging/ppu.desktop "$pkgdir/usr/share/applications/ppu.desktop"
  install -Dm644 packaging/ppu-config.desktop "$pkgdir/usr/share/applications/ppu-config.desktop"
  install -Dm644 assets/ppu.svg "$pkgdir/usr/share/icons/hicolor/scalable/apps/ppu.svg"
  install -Dm644 LICENSE-MIT "$pkgdir/usr/share/licenses/$pkgname/LICENSE-MIT"
  install -Dm644 LICENSE-APACHE "$pkgdir/usr/share/licenses/$pkgname/LICENSE-APACHE"
  install -Dm644 README.md "$pkgdir/usr/share/doc/$pkgname/README.md"
  install -Dm644 config/config.toml "$pkgdir/usr/share/doc/$pkgname/config.example.toml"
}
