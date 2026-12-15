# The compositor, from the fork's own package expression, built with this
# flake's nixpkgs. The wrapper tries the system's graphics driver before the
# Mesa driver from this build.
{inputs, ...}: {
  perSystem = {pkgs, ...}: {
    packages.shojiwm = pkgs.callPackage "${inputs.shojiwm}/nix/package.nix" {
      libgbm = pkgs.libgbm or pkgs.mesa;
      inherit (pkgs) xwayland;
    };
  };
}
