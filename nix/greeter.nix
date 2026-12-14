# The Windows 7 log-on screen as the display manager: greetd starts a
# Hyprland of its own with the screens given here, and that Hyprland runs
# `shojiwm-shell greeter`. Once it has started the chosen session, the
# Hyprland leaves and greetd runs the session.
#
# If the log-on screen leaves without starting a session (it crashed, or
# Ctrl+Alt+Delete left a log-on screen that drew nothing), greetd shows its
# text log-on (agreety) instead, which starts the default session: a broken
# log-on screen never keeps you out.
#
# The greeter keeps the last session chosen in its state folder
# (~greeter/.local/state/shojiwm-desktop/last-session).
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
  cfg = config.services.shojiwm-desktop-greeter;
  vt = toString config.services.greetd.settings.terminal.vt;
  transition = "/run/shojiwm-login";
  sessions = "${config.services.displayManager.sessionData.desktops}/share/wayland-sessions";

  # In the greeter's Hyprland: the log-on screen, then out. The mark tells
  # greetd's command below that a session was started.
  greeterSession = pkgs.writeShellScript "shojiwm-desktop-greeter" ''
    export SHOJIWM_GREETER_USER=${lib.escapeShellArg cfg.user}
    export SHOJIWM_GREETER_SESSIONS=${sessions}
    export SHOJIWM_GREETER_DEFAULT_SESSION=${lib.escapeShellArg cfg.defaultSession}
    export SHOJIWM_DESKTOP_PRIMARY_SCREEN=${lib.escapeShellArg cfg.mainScreen}
    # The pictures of the log-on screen are the configuration's.
    export SHOJIWM_SHELL_DIR=${package}/shell
    if ${lib.getExe shell} greeter; then
      touch "$XDG_RUNTIME_DIR/shojiwm-desktop-greeter-launched"
      # Start painting independently. greetd cannot run the session until we exit.
      printf 'start' > ${transition}
    fi
    # The configuration is Lua: dispatch takes a Lua call.
    ${pkgs.hyprland}/bin/hyprctl dispatch 'hl.dsp.exit()'
  '';

  hyprlandConfig = pkgs.writeText "shojiwm-desktop-greeter.lua" ''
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
        hl.exec_cmd("${greeterSession}")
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
        ecosystem = {
            no_update_news = true,
        },
        input = {
            kb_layout  = ${builtins.toJSON cfg.keyboard.layout},
            kb_variant = ${builtins.toJSON cfg.keyboard.variant},
            kb_options = ${builtins.toJSON cfg.keyboard.options},
            numlock_by_default = ${lib.boolToString cfg.keyboard.numLock},
        },
    })
  '';

  # greetd's command: the log-on screen, else the text log-on into the
  # default session.
  greeter = pkgs.writeShellScript "shojiwm-desktop-greeter-or-text" ''
    mark="$XDG_RUNTIME_DIR/shojiwm-desktop-greeter-launched"
    rm -f "$mark"
    # This compositor hosts only the login screen, not a desktop session.
    # Hide the console cursor between compositors. Restore it for agreety.
    printf '\033[?25l'
    # Hyprland writes its banner and log to its output: to the journal
    # (journalctl -t shojiwm-desktop-greeter), not over the log-on screen's
    # terminal before it draws.
    HYPRLAND_NO_SD_TARGET=1 HYPRLAND_NO_SD_VARS=1 \
      ${pkgs.systemd}/bin/systemd-cat -t shojiwm-desktop-greeter -- \
      ${pkgs.hyprland}/bin/start-hyprland -- --config ${hyprlandConfig}
    if [ -e "$mark" ]; then
      exit 0
    fi
    printf '\033[?25h'
    session=$(sed -n 's/^Exec=//p' ${sessions}/${lib.escapeShellArg cfg.defaultSession}.desktop | head -n 1)
    exec ${pkgs.greetd}/bin/agreety --cmd "''${session:-$SHELL}"
  '';
in {
  options.services.shojiwm-desktop-greeter = {
    enable = lib.mkEnableOption "the Windows 7 log-on screen of shojiwm-desktop, through greetd";

    user = lib.mkOption {
      type = lib.types.str;
      description = "The account the log-on screen logs on.";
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

    keyboard = {
      layout = lib.mkOption {
        type = lib.types.str;
        default = config.services.xserver.xkb.layout;
        defaultText = lib.literalExpression "config.services.xserver.xkb.layout";
      };
      variant = lib.mkOption {
        type = lib.types.str;
        default = config.services.xserver.xkb.variant;
        defaultText = lib.literalExpression "config.services.xserver.xkb.variant";
      };
      options = lib.mkOption {
        type = lib.types.str;
        default = config.services.xserver.xkb.options;
        defaultText = lib.literalExpression "config.services.xserver.xkb.options";
      };
      # The log-on screen knows no user yet, so it cannot restore one's state:
      # on, as most keyboards' number pads are used for digits.
      numLock = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = "Whether Num Lock is on on the log-on screen.";
      };
    };
  };

  config = lib.mkIf cfg.enable {
    # Only the greeter can signal a successful login. The worker receives two
    # device descriptors, not membership in the video or tty groups.
    systemd = {
      tmpfiles.rules = ["f ${transition} 0200 greeter - -"];
      paths.shojiwm-login = {
        wantedBy = ["multi-user.target"];
        pathConfig.PathChanged = transition;
      };
      services.shojiwm-login = {
        description = "Show the login background until the desktop takes the display";
        serviceConfig = {
          ExecStart = "${login}/bin/shojiwm-login ${login}/share/wallpaper.png ${vt}";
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

    services.greetd = {
      enable = true;
      settings.default_session.command = "${greeter}";
    };

    # The greeter keeps the last session chosen in its state folder
    # (~/.local/state).
    users.users.greeter = {
      home = "/var/lib/greeter";
      createHome = true;
    };
  };
}
