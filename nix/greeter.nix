# The Windows 7 log-on screen as the display manager: greetd starts a
# Hyprland of its own with the screens given here, and that Hyprland runs
# `paravent-shell greeter`. Once it has started the chosen session, the
# Hyprland leaves and greetd runs the session.
#
# If the log-on screen leaves without starting a session (it crashed, or
# Ctrl+Alt+Delete left a log-on screen that drew nothing), greetd shows its
# text log-on (agreety) instead, which starts the default session: a broken
# log-on screen never keeps you out.
#
# The greeter keeps the last session chosen in its state folder
# (~greeter/.local/state/paravent/greeter.json).
{
  package,
  shell,
  login,
}: {
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.services.paravent-greeter;
  vt = toString config.services.greetd.settings.terminal.vt;
  transitionPath = "/run/paravent-login";
  greeterJournal = "${pkgs.systemd}/bin/systemd-cat -t paravent-greeter --";
  sessions = "${config.services.displayManager.sessionData.desktops}/share/wayland-sessions";

  # In the greeter's Hyprland: the log-on screen, then out. The mark tells
  # greetd's command below that a session was started.
  greeterSession = pkgs.writeShellScript "paravent-greeter-session" ''
    export PATH=${lib.makeBinPath [pkgs.getent pkgs.systemd]}:$PATH
    export PARAVENT_GREETER_USERS=${lib.escapeShellArg (builtins.toJSON cfg.users)}
    export PARAVENT_GREETER_SESSIONS=${sessions}
    export PARAVENT_GREETER_DEFAULT_SESSION=${lib.escapeShellArg cfg.defaultSession}
    export PARAVENT_PRIMARY_SCREEN=${lib.escapeShellArg cfg.mainScreen}
    # The pictures of the log-on screen are the configuration's.
    export PARAVENT_SHELL_DIR=${package}/shell
    if ${lib.getExe shell} greeter; then
      ${pkgs.coreutils}/bin/touch "$PARAVENT_GREETER_RUN_DIR/launched"
      # Start painting independently. greetd cannot run the session until we exit.
      printf 'start' > ${transitionPath}
    fi
    # The configuration is Lua: dispatch takes a Lua call.
    ${pkgs.hyprland}/bin/hyprctl dispatch 'hl.dsp.exit()'
  '';

  hyprlandConfig = pkgs.writeText "paravent-greeter-hyprland.lua" ''
    ${lib.concatMapStrings (monitor: ''
        hl.monitor({
            output   = ${builtins.toJSON monitor.output},
            mode     = ${builtins.toJSON monitor.mode},
            position = ${builtins.toJSON monitor.position},
            scale    = ${toString monitor.scale},
        })
      '')
      cfg.monitors}
    hl.on("hyprland.start", function()
        -- Hyprland discards the output of commands it starts.
        hl.exec_cmd("${greeterJournal} ${greeterSession}")
    end)

    -- A way out of a log-on screen that draws nothing: greetd then shows
    -- its text log-on.
    hl.bind("CTRL + ALT + Delete", hl.dsp.exit())

    hl.config({
        misc = {
            disable_hyprland_logo   = true,
            force_default_wallpaper = 0,
        },
        animations = {
            enabled = false,
        },
        xwayland = {
            enabled = false,
        },
        cursor = {
            enable_hyprcursor = false,
        },
        ecosystem = {
            no_update_news = true,
        },
        input = {
            kb_layout          = ${builtins.toJSON cfg.keyboard.layout},
            kb_variant         = ${builtins.toJSON cfg.keyboard.variant},
            kb_options         = ${builtins.toJSON cfg.keyboard.options},
            numlock_by_default = ${lib.boolToString cfg.keyboard.numLock},
            repeat_rate        = ${toString cfg.keyboard.repeatRate},
            repeat_delay       = ${toString cfg.keyboard.repeatDelay},
        },
    })
  '';

  textLogon = pkgs.writeShellScript "paravent-greeter-text-logon" ''
    printf '\033[?25h'
    sessionFile=${sessions}/${lib.escapeShellArg cfg.defaultSession}.desktop
    session=
    if [ -r "$sessionFile" ]; then
      session=$(${pkgs.gnused}/bin/sed -n '/^Exec=/ { s/^Exec=//; p; q; }' "$sessionFile")
    fi
    exec ${config.services.greetd.package}/bin/agreety --cmd "''${session:-$SHELL}"
  '';

  greeterOrText = pkgs.writeShellScript "paravent-greeter-or-text" ''
    runDir=$(${pkgs.coreutils}/bin/mktemp -d "$XDG_RUNTIME_DIR/paravent-greeter.XXXXXXXX") \
      || exec ${textLogon}
    export PARAVENT_GREETER_RUN_DIR="$runDir"
    export PARAVENT_GREETER_PRESENTED="$runDir/presented"
    compositor=
    watcher=
    cleanup() {
      if [ -n "$watcher" ]; then
        kill "$watcher" 2>/dev/null || true
        wait "$watcher" 2>/dev/null || true
      fi
      if [ -n "$compositor" ]; then
        kill -KILL -- "-$compositor" 2>/dev/null || true
        wait "$compositor" 2>/dev/null || true
      fi
      ${pkgs.coreutils}/bin/rm -f "$runDir/presented" "$runDir/launched"
      ${pkgs.coreutils}/bin/rmdir "$runDir"
    }
    trap cleanup EXIT
    trap 'exit 1' HUP INT TERM
    # This compositor hosts only the login screen, not a desktop session.
    # Hide the console cursor between compositors. Restore it for agreety.
    printf '\033[?25l'
    unset WAYLAND_DEBUG
    export XCURSOR_THEME=${lib.escapeShellArg cfg.cursor.theme}
    export XCURSOR_SIZE=${toString cfg.cursor.size}
    ${lib.optionalString (cfg.cursor.package != null) ''
      export XCURSOR_PATH="${cfg.cursor.package}/share/icons''${XCURSOR_PATH:+:$XCURSOR_PATH}"
    ''}
    # Keep the compositor and its children together without leaving the seat.
    # Start Hyprland directly so a compositor crash takes the text path.
    set -m
    HYPRLAND_NO_SD_TARGET=1 HYPRLAND_NO_SD_VARS=1 \
      ${greeterJournal} ${lib.getExe pkgs.hyprland} --config ${hyprlandConfig} &
    compositor=$!
    set +m
    ${pkgs.coreutils}/bin/sleep ${toString cfg.startupTimeout} &
    watcher=$!
    wait -n -f -p finished "$compositor" "$watcher" || true
    if [ "''${finished:-}" = "$watcher" ]; then
      watcher=
      if [ -s "$PARAVENT_GREETER_PRESENTED" ]; then
        wait "$compositor" || true
      else
        printf 'Timed out waiting for the first frame\n' | ${greeterJournal}
        kill -TERM -- "-$compositor" 2>/dev/null || true
        ${pkgs.coreutils}/bin/sleep 2 &
        watcher=$!
        wait -n -f "$compositor" "$watcher" 2>/dev/null || true
      fi
    fi
    launched=false
    if [ -e "$runDir/launched" ]; then
      launched=true
    fi
    cleanup
    trap - EXIT
    if "$launched"; then
      exit 0
    fi
    exec ${textLogon}
  '';

  # Only the greeter can signal a successful login. The worker receives two
  # device descriptors, not membership in the video or tty groups.
  loginTransition = {
    tmpfiles.rules = ["f ${transitionPath} 0200 greeter - -"];
    paths.paravent-login = {
      wantedBy = ["multi-user.target"];
      pathConfig.PathChanged = transitionPath;
    };
    services.paravent-login = {
      description = "Show the login background until the desktop takes the display";
      serviceConfig = {
        ExecStart = "${login}/bin/paravent-login ${login}/share/wallpaper.png ${vt}";
        OpenFile = ["/dev/tty${vt}:vt:read-only" "/dev/fb0:screen"];
        DynamicUser = true;
        PrivateDevices = true;
        DeviceAllow = ["/dev/tty${vt} r" "/dev/fb0 rw"];
        ProtectHome = true;
        NoNewPrivileges = true;
        RuntimeMaxSec = 35;
        # A tty hangup invalidates the descriptor when the greeter signs out.
        SuccessExitStatus = "75";
        RestartForceExitStatus = "75";
        RestartSec = 0;
      };
      unitConfig.ConditionPathExists = "/dev/fb0";
    };
  };
in {
  options.services.paravent-greeter = {
    enable = lib.mkEnableOption "the Paravent log-on screen through greetd";

    startupTimeout = lib.mkOption {
      type = lib.types.ints.positive;
      default = 15;
      description = "Seconds to wait for the first graphical log-on frame before offering text log-on.";
    };

    users = lib.mkOption {
      type = lib.types.nonEmptyListOf lib.types.str;
      default = config.services.paravent.users or [];
      defaultText = lib.literalExpression "config.services.paravent.users";
      description = ''
        The normal accounts the graphical log-on screen lists, in order.
        Set this option if the Paravent desktop does not supply an account list.
      '';
    };

    defaultSession = lib.mkOption {
      type = lib.types.str;
      default =
        if config.services.displayManager.defaultSession != null
        then config.services.displayManager.defaultSession
        else "";
      defaultText = lib.literalExpression "config.services.displayManager.defaultSession";
      example = "shojiwm-uwsm";
      description = ''
        The session chosen the first time, and the one the text log-on
        starts, by its .desktop file name without the extension.
      '';
    };

    mainScreen = lib.mkOption {
      type = lib.types.str;
      default = "";
      example = "HDMI-A-1";
      description = "Connector of the screen with the log-on box; the others stay black. Empty: the first.";
    };

    monitors = lib.mkOption {
      type = lib.types.listOf (lib.types.submodule {
        options = {
          output = lib.mkOption {type = lib.types.str;};
          mode = lib.mkOption {
            type = lib.types.str;
            default = "preferred";
          };
          position = lib.mkOption {
            type = lib.types.str;
            default = "auto";
          };
          scale = lib.mkOption {
            type = lib.types.number;
            default = 1;
          };
        };
      });
      default = [];
      description = "The screens, as Hyprland's monitor rules. Empty: Hyprland's defaults.";
    };

    keyboard =
      {
        layout = lib.mkOption {
          type = lib.types.str;
          default = config.services.xserver.xkb.layout;
          defaultText = lib.literalExpression "config.services.xserver.xkb.layout";
          description = "XKB layout of the log-on screen.";
        };
        variant = lib.mkOption {
          type = lib.types.str;
          default = config.services.xserver.xkb.variant;
          defaultText = lib.literalExpression "config.services.xserver.xkb.variant";
          description = "XKB variant of the log-on screen.";
        };
        options = lib.mkOption {
          type = lib.types.str;
          default = config.services.xserver.xkb.options;
          defaultText = lib.literalExpression "config.services.xserver.xkb.options";
          description = "XKB options of the log-on screen.";
        };
        # The log-on screen knows no user yet, so it cannot restore one's state:
        # on, as most keyboards' number pads are used for digits.
        numLock = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Whether Num Lock is on on the log-on screen.";
        };
      }
      // import ./greeter-key-repeat.nix {inherit lib;};

    cursor = {
      package = lib.mkOption {
        type = lib.types.nullOr lib.types.package;
        default = pkgs.adwaita-icon-theme;
        defaultText = lib.literalExpression "pkgs.adwaita-icon-theme";
        description = "Package with cursor themes under share/icons. Null leaves XCURSOR_PATH unchanged.";
      };

      theme = lib.mkOption {
        type = lib.types.str;
        default = "Adwaita";
        description = "Name of the XCursor theme for the log-on screen.";
      };

      size = lib.mkOption {
        type = lib.types.ints.positive;
        default = 32;
        description = "Cursor size in logical pixels, before output scaling.";
      };
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = lib.all (user: config.users.users.${user}.isNormalUser or false) cfg.users;
        message = "services.paravent-greeter.users must contain only normal NixOS user accounts.";
      }
      {
        assertion = lib.length (lib.unique cfg.users) == lib.length cfg.users;
        message = "services.paravent-greeter.users must list each account only once.";
      }
    ];

    systemd = loginTransition;

    # logind uses polkit to authorize the greeter's power menu.
    security.polkit.enable = lib.mkDefault true;

    services.greetd = {
      enable = true;
      settings.default_session.command = "${greeterOrText}";
    };

    # The greeter keeps the last session chosen in its state folder
    # (~/.local/state).
    users.users.greeter = {
      home = "/var/lib/greeter";
      createHome = true;
    };
  };
}
