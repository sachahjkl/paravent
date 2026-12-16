{
  perSystem = {
    config,
    pkgs,
    ...
  }: {
    packages.workspace-test = import ../tests/screen-workspaces.nix {
      inherit pkgs;
      inherit (config.packages) shojiwm shell;
      desktop = config.packages.config;
    };
  };
}
