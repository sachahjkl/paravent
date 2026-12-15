# The Windows 7 log-on screen as the display manager: greetd starts a
# ShojiWM of its own with the screens given here. It runs `paravent-shell greeter`
# and leaves before greetd runs the chosen session.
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
  shojiwm,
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
  compositorProgram = lib.getExe shojiwm;
  sessions = "${config.services.displayManager.sessionData.desktops}/share/wayland-sessions";

  # In the greeter's compositor: the log-on screen, then out. The mark tells
  # greetd's command below that a session was started.
  greeterSession = pkgs.writeShellScript "paravent-greeter-session" ''
    export PATH=${lib.makeBinPath [pkgs.getent pkgs.systemd]}:$PATH
    export XDG_STATE_HOME="$PARAVENT_GREETER_STATE_HOME"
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
    exec ${compositorProgram} --quit
  '';

  monitorRules = lib.listToAttrs (map (monitor: let
    mode = builtins.match "([1-9][0-9]*)x([1-9][0-9]*)(@([0-9]+([.][0-9]+)?))?" monitor.mode;
    position = builtins.match "(-?[0-9]+)x(-?[0-9]+)" monitor.position;
    numberAt = parts: index: builtins.fromJSON (builtins.elemAt parts index);
  in
    lib.nameValuePair monitor.output {
      resolution =
        if monitor.mode == "preferred"
        then "best"
        else if mode == null
        then throw "Invalid greeter monitor mode: ${monitor.mode}. Use preferred or WIDTHxHEIGHT[@HZ]."
        else
          {
            width = numberAt mode 0;
            height = numberAt mode 1;
          }
          // lib.optionalAttrs (builtins.elemAt mode 3 != null) {
            refreshRate = numberAt mode 3;
          };
      position =
        if monitor.position == "auto"
        then "auto"
        else if position == null
        then throw "Invalid greeter monitor position: ${monitor.position}. Use auto or XxY."
        else {
          x = numberAt position 0;
          y = numberAt position 1;
        };
      inherit (monitor) scale;
    })
  cfg.monitors);
  greeterConfigSource = pkgs.writeText "paravent-greeter.ts" ''
    import { COMPOSITOR } from "shoji_wm";
    import type { DisplayConfigDraft } from "shoji_wm/types";

    // The runtime requires a composition callback even with only layer surfaces.
    COMPOSITOR.window.composition = () => null;
    const monitors: DisplayConfigDraft = ${builtins.toJSON monitorRules};
    COMPOSITOR.output.configure(({ connected }) =>
      Object.fromEntries(connected.map(({ name }) => [name, monitors[name] ?? monitors[""] ?? {
        resolution: "best", position: "auto", scale: 1,
      }])),
    );
    COMPOSITOR.input.configure((input) => {
      input.global = { keyboard: ${builtins.toJSON (cfg.keyboard
      // {
        numLock =
          if cfg.keyboard.numLock
          then "on"
          else "off";
      })} };
    });
    COMPOSITOR.cursor.configure(${builtins.toJSON {inherit (cfg.cursor) size theme;}});
    COMPOSITOR.key.bind("leave-log-on", "Ctrl+Alt+Delete", () => {
      COMPOSITOR.process.spawn({ command: ["${compositorProgram}", "--quit"] });
    });
    COMPOSITOR.process.once("log-on", {
      command: ["${pkgs.systemd}/bin/systemd-cat", "-t", "paravent-greeter", "--", "${greeterSession}"],
    });
  '';
  greeterConfig = pkgs.runCommand "paravent-greeter-config" {} ''
    mkdir -p "$out/node_modules"
    cp ${greeterConfigSource} "$out/greeter.ts"
    ln -s ${shojiwm}/lib/shojiwm/packages/shoji_wm "$out/node_modules/shoji_wm"
    printf '%s\n' '{"private":true,"type":"module","dependencies":{"shoji_wm":"file:./node_modules/shoji_wm"}}' > "$out/package.json"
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
    export PARAVENT_GREETER_STATE_HOME="''${XDG_STATE_HOME:-$HOME/.local/state}"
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
      ${pkgs.coreutils}/bin/rm -r -- "$runDir"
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
    export XDG_CACHE_HOME="$HOME/.cache"
    if ! ${pkgs.coreutils}/bin/mkdir -p -- "$XDG_CACHE_HOME" 2>/dev/null \
      || [ ! -w "$XDG_CACHE_HOME" ] || [ ! -x "$XDG_CACHE_HOME" ]; then
      XDG_CACHE_HOME="$runDir/cache"
    fi
    # Keep the compositor and its children together without leaving the seat.
    set -m
    XDG_STATE_HOME="$runDir/state" SHOJI_PUBLISH_ACTIVATION_ENV=off SHOJI_XWAYLAND=off \
      ${greeterJournal} ${compositorProgram} --tty --log-off --config ${greeterConfig}/greeter.ts &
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

    startUserManagersAtBoot = lib.mkOption {
      type = lib.types.nullOr lib.types.bool;
      default = null;
      example = true;
      description = ''
        Set lingering for the log-on accounts. If true, their systemd user managers
        start at boot and stay active after log-out. Null leaves each account's
        lingering unchanged. The graphical session still waits for authentication.
      '';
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
      description = "The screens. Use preferred or WIDTHxHEIGHT[@HZ] for the mode, and auto or XxY for the position.";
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

    users.users = lib.mkMerge [
      {
        # The greeter keeps the last session chosen in its state folder.
        greeter = {
          home = "/var/lib/greeter";
          createHome = true;
        };
      }
      (lib.mkIf (cfg.startUserManagersAtBoot != null) (lib.genAttrs cfg.users (_: {
        linger = lib.mkDefault cfg.startUserManagersAtBoot;
      })))
    ];
  };
}
