# nixosModules.default: the whole desktop session on NixOS. ShojiWM (its own
# module, programs.shojiwm), the configuration in each user's
# ~/.config/shojiwm, the shell, the GlobalShortcuts portal, the Aero icon
# theme, the GTK themes and the Paravent session. The log-on screen is
# services.paravent-greeter (nix/greeter.nix), imported here.
{
  inputs,
  self,
  withSystem,
  ...
}: {
  flake.nixosModules.default = {
    key = "paravent#nixosModules.default";
    imports = [
      inputs.shojiwm.nixosModules.default
      self.nixosModules.greeter
      ({
        config,
        lib,
        pkgs,
        ...
      }: let
        cfg = config.services.paravent;
        packages = withSystem pkgs.stdenv.hostPlatform.system (perSystem: perSystem.config.packages);

        # A checkout is linked as is: its files change without a rebuild.
        configSource =
          if cfg.checkout == null
          then packages.config
          else cfg.checkout;

        # nm-applet's autostart entry is only replaced where nm-applet is
        # installed: elsewhere the copy would start a program that is not there.
        # By name: comparing packages would evaluate every store path.
        hasNetworkManagerApplet =
          config.programs.nm-applet.enable
          || lib.any (package: lib.getName package == lib.getName pkgs.networkmanagerapplet) config.environment.systemPackages;

        # desktop-file-edit rejects ShojiWM as an unregistered desktop name.
        # Keep the original exclusions and the settings for other sessions.
        outsideShojiWM = package: name:
          pkgs.runCommand "${name}-not-in-shojiwm.desktop" {} ''
            awk '
              /^\[Desktop Entry\]$/ { main = 1; print; next }
              /^\[/ && main { if (!seen) print "NotShowIn=ShojiWM;"; main = 0 }
              main && /^NotShowIn=/ { seen = 1; sub(/;?$/, ";ShojiWM;") }
              { print }
              END { if (main && !seen) print "NotShowIn=ShojiWM;" }
            ' ${package}/etc/xdg/autostart/${name}.desktop > "$out"
          '';
      in {
        options.services.paravent = {
          enable = lib.mkEnableOption "the Paravent desktop session";

          users = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [];
            example = ["alice"];
            description = ''
              The accounts whose ~/.config/shojiwm holds the desktop's
              configuration. Their src, assets and shell link to it; ShojiWM's
              init-config writes the rest at each activation.
            '';
          };

          # A string, not a path: a path would be copied to the store, and the
          # checkout would then change only with a rebuild.
          checkout = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
            example = "/home/alice/Projects/paravent";
            description = ''
              Path of a Paravent checkout. If set, ~/.config/shojiwm
              links to this checkout instead of the packaged configuration.
            '';
          };

          # The programs the desktop opens for its roles: by default the author's
          # (inspecteur, classeur, papier, cliche). Each package is installed;
          # null installs none and keeps only the command.
          programs = let
            # backgroundArguments: how the program starts to wait in the
            # notification area for the session (null: it does not).
            role = description: package: command: backgroundArguments:
              lib.mkOption {
                inherit description;
                default = {};
                type = lib.types.submodule ({config, ...}: {
                  options = {
                    package = lib.mkOption {
                      type = lib.types.nullOr lib.types.package;
                      default = package;
                      defaultText = lib.literalMD "the author's program, where it is built (x86_64-linux)";
                      description = "The program's package, installed with the session; null for none.";
                    };
                    command = lib.mkOption {
                      type = lib.types.str;
                      default = command;
                      description = "The command the desktop runs for this role.";
                    };
                    background = lib.mkOption {
                      type = lib.types.nullOr lib.types.str;
                      default =
                        if config.package == null || backgroundArguments == null
                        then null
                        else lib.concatStringsSep " " ([(lib.getExe config.package)] ++ lib.optional (backgroundArguments != "") backgroundArguments);
                      defaultText = lib.literalMD "the package's program, started for the session where the role needs one running";
                      description = ''
                        A command that runs for the whole ShojiWM session (a user
                        service of the graphical session, started again if it
                        fails): the clipboard history must be there to keep what
                        is copied, the screen capture to hold Print Screen. null
                        starts nothing.
                      '';
                    };
                  };
                });
              };
            ours = name: inputs.${name}.packages.${pkgs.stdenv.hostPlatform.system}.default or null;
          in {
            taskManager = role "The task manager: Ctrl+Shift+Escape, the taskbar's and the clock's menus." (ours "inspecteur") "uwsm app -- inspecteur" null;
            systemMonitor = role "What the CPU Meter gadget's button opens." null "uwsm app -- inspecteur --section performance" null;
            fileManager = role "The file manager: the desktop's folders, Computer, the keys that open a folder." (ours "classeur") "uwsm app -- classeur" null;
            clipboard = role "The clipboard history: Super+V." (ours "papier") "papier toggle" "--hidden";
            screenCapture = role ''
              The screen capture. An empty command: the program binds Print
              Screen itself (through the GlobalShortcuts portal), as cliche
              does, and the compositor leaves the key to it.
            '' (ours "cliche") "" "";
          };

          # The GTK theme of the session. The shell's light or dark switch
          # (shell/gtk-switch.sh) moves it to the light or dark name of the
          # desktop's look, so the names of each look are options too.
          gtkTheme = let
            # gtk-switch.sh reads the names as "look:light:dark" words.
            themeName = lib.types.strMatching "[^[:space:]:]+";
            look = title: lightName: darkName:
              lib.mkOption {
                description = "The GTK themes of the ${title} look.";
                default = {};
                type = lib.types.submodule {
                  options = {
                    lightName = lib.mkOption {
                      type = themeName;
                      default = lightName;
                      description = "The GTK theme of the ${title} look in light.";
                    };
                    darkName = lib.mkOption {
                      type = themeName;
                      default = darkName;
                      description = "The GTK theme of the ${title} look in dark.";
                    };
                  };
                };
              };
          in {
            enable = lib.mkEnableOption "the desktop's GTK themes: installed, chosen by the session's dconf profile and switched with the look and with light or dark" // {default = true;};

            package = lib.mkOption {
              type = lib.types.nullOr lib.types.package;
              default = packages.gtk-theme;
              defaultText = lib.literalMD "Paravent's `packages.gtk-theme` (Kernel, Aero and i3, light and dark)";
              description = "The package of the GTK themes, installed with the session; null for none, for themes installed otherwise.";
            };

            name = lib.mkOption {
              type = themeName;
              default = cfg.gtkTheme.kernel.darkName;
              defaultText = lib.literalExpression "config.services.paravent.gtkTheme.kernel.darkName";
              description = ''
                The GTK theme the session's dconf profile chooses (the
                desktop starts in the Kernel look). A value in the user's
                dconf database comes first; the shell writes one there when
                the look or light and dark change.
              '';
            };

            kernel = look "Kernel" "Kernel" "Kernel-dark";
            aero = look "Aero" "Aero" "Aero-dark";
            i3 = look "i3" "Paravent-i3" "Paravent-i3-dark";
          };

          # Qt in this session only: its palette, fonts and dialogs from the
          # GTK theme (Qt's own gtk3 platform theme, so the look and light or
          # dark follow the GTK theme), drawn with Qt's Fusion style. The
          # other sessions keep their Qt settings.
          qt.enable = lib.mkEnableOption "Qt programs that follow the desktop's GTK theme (gtk3 platform theme, Fusion style) in this session" // {default = true;};

          numLock = lib.mkOption {
            type = lib.types.enum ["on" "off" "restore"];
            default = "restore";
            description = "Num Lock when the session starts: on, off, or as it was at the end of the last session (the compositor remembers it).";
          };

          fileManagerEntry = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = "classeur.desktop";
            description = "The desktop entry that opens folders (inode/directory) in this session only; null leaves the system's choice.";
          };

          environment = lib.mkOption {
            type = lib.types.attrsOf lib.types.str;
            default = {};
            example = {
              PARAVENT_TERMINAL = "uwsm app -- kitty";
              PARAVENT_OUTPUTS = "DP-2,2560x1440@180,0x0,1.25";
            };
            description = ''
              The session's environment, written to uwsm's env file for
              Paravent: PARAVENT_* (see "Changing it" in the README),
              XKB_DEFAULT_*, and any other variable. An empty value is left
              out. The XKB variables default to services.xserver.xkb, and
              DCONF_PROFILE to the session's profile.
            '';
          };
        };

        config = lib.mkIf cfg.enable {
          programs = {
            shojiwm = {
              enable = true;
              # Keep the CI build unless the user asks ShojiWM to wrap another satellite.
              package = lib.mkDefault (
                if config.programs.shojiwm.xwaylandSatellite.enable
                then packages.shojiwm
                else builtins.removeAttrs packages.shojiwm ["override"]
              );
              # Creates package.json and the shoji_wm link in ~/.config/shojiwm.
              initConfig = {
                enable = true;
                inherit (cfg) users;
              };
            };

            # The Paravent session below.
            uwsm.enable = true;

            # The session's dconf profile: the same user database as the other
            # sessions', so the settings stay shared, and before the system
            # ones a database that chooses the Aero icon theme, the desktop's
            # icons, and the desktop's GTK theme, for Thunar and the other GTK
            # programs. A value written to the user database would still come
            # first, in every session.
            dconf = {
              enable = true;
              profiles.paravent = {
                enableUserDb = true;
                databases =
                  [
                    {
                      settings."org/gnome/desktop/interface" =
                        {icon-theme = "Aero";}
                        // lib.optionalAttrs cfg.gtkTheme.enable {
                          gtk-theme = cfg.gtkTheme.name;
                          # The themes draw the shell's scroll bar: always
                          # there, not an indicator that hides.
                          overlay-scrolling = false;
                        };
                    }
                  ]
                  ++ config.programs.dconf.profiles.user.databases or [];
              };
            };
          };

          services = {
            udisks2.enable = lib.mkDefault true;
            paravent.environment = lib.mapAttrs (_: lib.mkDefault) {
              # ShojiWM sets no keymap; libxkbcommon then reads these.
              XKB_DEFAULT_LAYOUT = config.services.xserver.xkb.layout;
              XKB_DEFAULT_VARIANT = config.services.xserver.xkb.variant;
              XKB_DEFAULT_OPTIONS = config.services.xserver.xkb.options;
              # The dconf profile below: the Aero icon theme in this session.
              DCONF_PROFILE = "paravent";
              PARAVENT_TASK_MANAGER = cfg.programs.taskManager.command;
              PARAVENT_SYSTEM_MONITOR = cfg.programs.systemMonitor.command;
              PARAVENT_FILE_MANAGER = cfg.programs.fileManager.command;
              PARAVENT_CLIPBOARD = cfg.programs.clipboard.command;
              # The GTK themes of each look, for shell/gtk-switch.sh; "none":
              # it moves any theme to its own light or dark variant only.
              PARAVENT_GTK_THEMES =
                if cfg.gtkTheme.enable
                then
                  lib.concatMapStringsSep " " (look: "${look}:${cfg.gtkTheme.${look}.lightName}:${cfg.gtkTheme.${look}.darkName}")
                  ["kernel" "aero" "i3"]
                else "none";
              # ShojiWM's ScreenCast portal asks the shell's own dialog what
              # to share, instead of its built-in picker. A full path: the
              # portal is a user service, with systemd's PATH.
              SHOJIWM_PORTAL_PICKER = "${lib.getExe packages.shell} pick-source";
              # src/index.tsx gives it to the compositor's keyboard config.
              PARAVENT_NUM_LOCK = cfg.numLock;
              QT_QPA_PLATFORMTHEME = lib.optionalString cfg.qt.enable "gtk3";
              QT_STYLE_OVERRIDE = lib.optionalString cfg.qt.enable "Fusion";
              # "none": the compositor binds no Print Screen key (src/index.tsx).
              PARAVENT_SCREENSHOT =
                if cfg.programs.screenCapture.command == ""
                then "none"
                else cfg.programs.screenCapture.command;
            };

            # The Paravent session. Keep its file name for the display manager
            # and the greeter's saved session. uwsm stops graphical-session.target
            # when the compositor exits or crashes. The plain "ShojiWM" session
            # leaves it active after a crash, and uwsm then refuses to start
            # another compositor. ShojiWM puts WAYLAND_DISPLAY into the systemd
            # activation environment itself, which is what uwsm waits for.
            #
            # X-NIXOS-SYSTEMD-AWARE stops the NixOS session wrapper from
            # starting nixos-fake-graphical-session.target before uwsm, which
            # then refuses to start. programs.uwsm.waylandCompositors writes no
            # DesktopNames, so the session file is written here.
            displayManager.sessionPackages = [
              ((pkgs.writeTextDir "share/wayland-sessions/shojiwm-uwsm.desktop" ''
                  [Desktop Entry]
                  Name=Paravent
                  Comment=A complete desktop environment
                  Exec=${lib.getExe config.programs.uwsm.package} start -e -D ShojiWM shojiwm.desktop
                  DesktopNames=ShojiWM;X-NIXOS-SYSTEMD-AWARE
                  Type=Application
                '')
                // {providedSessions = ["shojiwm-uwsm"];})
            ];
          };

          environment = {
            etc =
              {
                # The session's environment, through uwsm's env file for
                # ShojiWM (XDG_CURRENT_DESKTOP lowercased): uwsm exports it to
                # the systemd user manager, which starts the compositor.
                # environment.sessionVariables does not reach it: the manager
                # already has __NIXOS_SET_ENVIRONMENT_DONE, so the login
                # profile skips /etc/set-environment.
                # Folders open in the chosen file manager in this session only.
                # GIO and xdg-mime read <desktop>-mimeapps.list
                # (XDG_CURRENT_DESKTOP lowercased) before mimeapps.list; the
                # other sessions keep theirs.
                "xdg/shojiwm-mimeapps.list" = lib.mkIf (cfg.fileManagerEntry != null) {
                  text = ''
                    [Default Applications]
                    inode/directory=${cfg.fileManagerEntry}
                  '';
                };
                "xdg/uwsm/env-shojiwm".text = lib.concatStrings (lib.mapAttrsToList
                  (name: value: "export ${name}=${lib.escapeShellArg value}\n")
                  (lib.filterAttrs (_: value: value != "") cfg.environment));
              }
              // lib.optionalAttrs config.services.blueman.enable {
                # Only one agent can receive incoming pairing requests in this session.
                "xdg/autostart/blueman.desktop".source = outsideShojiWM pkgs.blueman "blueman";
              }
              // lib.optionalAttrs hasNetworkManagerApplet {
                # The shell has its own network icon and panel: nm-applet stays
                # out of this session, in the others it still starts.
                # /etc/xdg comes first in XDG_CONFIG_DIRS, so this copy of its
                # autostart entry hides the package's.
                "xdg/autostart/nm-applet.desktop".source = outsideShojiWM pkgs.networkmanagerapplet "nm-applet";
              };

            # What the desktop itself needs at run time.
            systemPackages =
              [
                # The shell: taskbar, Start menu, desktop, panels, lock screen.
                packages.shell
                packages.icon-theme
                pkgs.util-linux
                pkgs.udisks2
                pkgs.curl
                pkgs.zip
                pkgs.openssl
                pkgs.fontconfig
                pkgs.usbutils
                pkgs.cups
                # The Aero icon theme inherits Oxygen.
                pkgs.kdePackages.oxygen-icons
                # The text face of the configuration and the shell.
                pkgs.inter
                # Super+V and the shell's clipboard.
                pkgs.wl-clipboard
              ]
              ++ lib.optional (cfg.gtkTheme.enable && cfg.gtkTheme.package != null) cfg.gtkTheme.package
              ++ lib.filter (package: package != null) (map (role: role.package) (lib.attrValues cfg.programs));
          };

          # The GlobalShortcuts portal of Paravent: programs such as
          # Hex bind their keys through it. ShojiWM's own portal has only
          # ScreenCast. The name is the desktop's in lowercase:
          # xdg-desktop-portal reads shojiwm-portals.conf, where ShojiWM's
          # module puts its own choices.
          xdg.portal = {
            extraPortals = [packages.portal];
            config.shojiwm."org.freedesktop.impl.portal.GlobalShortcuts" = ["paravent"];
          };

          systemd = {
            # A drop-in on the unit the package installs, as a plain file:
            # NixOS's service options would write it with a PATH of its own
            # (coreutils, grep, sed, systemd), which the portal then lives
            # with; GIO, finding no browser on it, offered no app for a link.
            #
            # xdg-desktop-portal runs only inside a graphical session. It reads
            # the desktop (XDG_CURRENT_DESKTOP) once, as it starts; woken by
            # D-Bus between two sessions it had none, and kept no
            # GlobalShortcuts for the next one. A call before fails; the next
            # one, in the session, starts it right.
            packages = [
              (pkgs.writeTextDir "lib/systemd/user/xdg-desktop-portal.service.d/session.conf" ''
                [Unit]
                Requisite=graphical-session.target
                After=graphical-session.target
              '')
            ];

            user = {
              # xdg-desktop-portal reads the desktop's portals.conf at its start,
              # by XDG_CURRENT_DESKTOP. Between two sessions (the user manager
              # lives on: another login keeps it), a call over D-Bus starts it
              # without that variable, and it then offers no GlobalShortcuts.
              # Once the session's variables are in, before
              # graphical-session.target (the programs that bind keys start
              # after it), it is started again if it runs.
              services =
                {
                  paravent-portal-refresh = {
                    description = "Refresh xdg-desktop-portal with Paravent's session variables";
                    wantedBy = ["wayland-session@shojiwm.desktop.target"];
                    after = ["wayland-wm@shojiwm.desktop.service"];
                    before = ["graphical-session.target" "wayland-session@shojiwm.desktop.target"];
                    serviceConfig = {
                      Type = "oneshot";
                      ExecStart = "${pkgs.systemd}/bin/systemctl --user try-restart xdg-desktop-portal.service";
                    };
                  };
                }
                # The roles' programs that wait in the notification area for the
                # session (programs.<role>.background), in this session only: the
                # user manager starts graphical-session.target for the others too.
                // lib.mapAttrs' (name: role:
                  lib.nameValuePair "paravent-${name}" {
                    description = "Paravent's ${name} program (${role.background})";
                    wantedBy = ["graphical-session.target"];
                    partOf = ["graphical-session.target"];
                    after = ["graphical-session.target"];
                    unitConfig.ConditionEnvironment = "XDG_CURRENT_DESKTOP=ShojiWM";
                    # The session's PATH, not NixOS's minimal one: the programs
                    # start others (a browser, an editor, wl-copy).
                    environment.PATH = lib.mkForce null;
                    serviceConfig = {
                      ExecStart = role.background;
                      Restart = "on-failure";
                      RestartSec = 2;
                    };
                  }) (lib.filterAttrs (_: role: role.background != null) cfg.programs);

              tmpfiles.users = lib.genAttrs cfg.users (user: {
                rules = map (name: "L+ ${config.users.users.${user}.home}/.config/shojiwm/${name} - - - - ${configSource}/${name}") [
                  "src"
                  "assets"
                  "shell"
                ];
              });
            };
          };
        };
      })
    ];
  };
}
