{pkgs}:
pkgs.stdenv.mkDerivation {
  pname = "shojiwm-login";
  version = "1";
  src = ../crates/login;
  nativeBuildInputs = [pkgs.pkg-config pkgs.librsvg];
  buildInputs = [pkgs.cairo pkgs.pango pkgs.systemd];
  buildPhase = ''
    rsvg-convert ${../shell/assets/kernel/wallpaper.svg} -o wallpaper.png
    $CC -std=gnu11 -Wall -Wextra -Werror login_linux.c art.c \
      $(pkg-config --cflags --libs pangocairo libsystemd) -lm -o shojiwm-login
  '';
  installPhase = ''
    install -Dm755 shojiwm-login "$out/bin/shojiwm-login"
    install -Dm644 wallpaper.png "$out/share/wallpaper.png"
  '';
}
