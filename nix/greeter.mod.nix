# The Windows 7 log-on screen as the display manager (greetd): see
# nix/greeter.nix and services.paravent-greeter.
{
  self,
  withSystem,
  ...
}: {
  flake.nixosModules.greeter = {
    # The key lets nixosModules.default import this module while a system
    # imports it too.
    key = "paravent#nixosModules.greeter";
    imports = [
      ({
        config,
        lib,
        pkgs,
        ...
      }: let
        packages = withSystem pkgs.stdenv.hostPlatform.system (perSystem: perSystem.config.packages);
      in
        import ./greeter.nix {
          package = packages.default;
          inherit (packages) shell login shojiwm;
        } {inherit config lib pkgs;})
    ];
  };

  perSystem = {
    config,
    pkgs,
    ...
  }: let
    testModule = shell:
      import ./greeter.nix {
        package = config.packages.default;
        inherit (config.packages) login shojiwm;
        inherit shell;
      };
  in {
    packages.login = import ./login.nix {inherit pkgs;};
    packages.greeter-fonts-test = import ../tests/greeter-fonts.nix {
      inherit pkgs;
      module = self.nixosModules.default;
    };

    # The log-on screen in a VM: greetd, ShojiWM, paravent-shell greeter, a password,
    # and the session it starts.
    checks.greeter = import ../tests/greeter.nix {
      inherit pkgs;
      shojiwm = pkgs.lib.getExe config.packages.shojiwm;
      module = self.nixosModules.greeter;
      tracedModule = testModule (pkgs.writeShellScriptBin "paravent-shell" ''
        export WAYLAND_DEBUG=client
        exec ${pkgs.lib.getExe config.packages.shell} "$@"
      '');
      stalledModule = testModule (pkgs.writeShellScriptBin "paravent-shell" ''
        printf 'Test greeter is waiting without a frame\n'
        exec ${pkgs.coreutils}/bin/sleep infinity
      '');
    };
  };
}
