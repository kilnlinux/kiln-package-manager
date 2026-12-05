# Build from this repository's checked-out source; releases pin that checkout by tag.
pkgname=kiln
pkgver=0.1.1
pkgrel=1
pkgdesc='Declarative package profiles for Kiln Linux, on top of pacman'
arch=('x86_64')
url='https://github.com/kilnlinux/kiln-package-manager'
license=('MIT')
# Refuse updates on systems older than the libraries used to build this binary.
# Upstream version only (2.44, not 2.44+r78-1): Arch-based build hosts such as
# CachyOS carry later snapshots of the same release, which Arch doesn't have.
_upstream() { pacman -Q "$1" | cut -d' ' -f2 | cut -d+ -f1 | cut -d- -f1; }
depends=('pacman' "glibc>=$(_upstream glibc)" "gcc-libs>=$(_upstream gcc-libs)")
makedepends=('rust')
options=('!debug')
# Keep makepkg's cleanbuild directory separate from Cargo's tracked src/.
[[ $BUILDDIR != "$startdir" ]] || BUILDDIR="$startdir/.makepkg"

build() {
    cargo build --release --locked --manifest-path "$startdir/Cargo.toml"
}

check() {
    cargo test --locked --manifest-path "$startdir/Cargo.toml"
}

package() {
    install -Dm755 "$startdir/target/release/kiln" "$pkgdir/usr/bin/kiln"
    install -Dm644 "$startdir/LICENSE" "$pkgdir/usr/share/licenses/kiln/LICENSE"
}
