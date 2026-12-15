{
  description = "A complete desktop environment";

  nixConfig = {
    extra-substituters = ["https://cache.froment.software"];
    extra-trusted-public-keys = ["homelab-cache-1:ZaUHSv8slKsAKc9kd0AGI8p1HUjUumfho7ShgUVlnUg="];
  };

  inputs = {
    nixpkgs.url = "https://flakehub.com/f/NixOS/nixpkgs/0.2611";

    flake-parts = {
      url = "https://flakehub.com/f/hercules-ci/flake-parts/0.1";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };

    git-hooks = {
      url = "https://flakehub.com/f/cachix/git-hooks.nix/0.1";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # The compositor: the author's fork, whose integration branch carries what
    # this config uses before upstream has it (labels' textShadow; see its
    # FORK.md). Its source is also the TypeScript package the config is
    # checked against, and its NixOS module is the base of ours.
    shojiwm = {
      url = "github:sachahjkl/ShojiWM/integration";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Keep the releases' Nixpkgs pins to use their cached packages.
    # The Git URLs include the submodules that the packages build from.
    inspecteur = {
      url = "git+https://github.com/sachahjkl/inspecteur?ref=refs/tags/v0.36.0&submodules=1";
      inputs.git-hooks.follows = "git-hooks";
    };
    classeur = {
      url = "git+https://github.com/sachahjkl/classeur?ref=refs/tags/v0.67.0&submodules=1";
      inputs.git-hooks.follows = "git-hooks";
    };
    papier = {
      url = "git+https://github.com/sachahjkl/papier?ref=refs/tags/v0.47.1&submodules=1";
      inputs.git-hooks.follows = "git-hooks";
    };
    cliche = {
      url = "git+https://github.com/sachahjkl/cliche?ref=refs/tags/v0.38.4&submodules=1";
      inputs.git-hooks.follows = "git-hooks";
    };

    # The toolkit whose changelog package tools/desktoptool uses (-collection:gt=<it>/src). The
    # development shell gives its path in $GUI_TOOLKIT_SRC.
    gui-toolkit = {
      url = "github:sachahjkl/gui_toolkit/v0.191.1";
      flake = false;
    };
  };

  # Each part of the flake is a flake-parts module in nix/*.mod.nix.
  outputs = inputs:
    inputs.flake-parts.lib.mkFlake {inherit inputs;} ({lib, ...}: let
      # The release version: tools/desktoptool reads and writes the first
      # `version = "x";` of this file, beside Cargo.toml's and Cargo.lock's.
      version = "0.2.0";
    in {
      systems = ["x86_64-linux" "aarch64-linux"];

      _module.args.version = version;

      imports = lib.filter (path: lib.hasSuffix ".mod.nix" (toString path)) (lib.filesystem.listFilesRecursive ./nix);
    });
}
