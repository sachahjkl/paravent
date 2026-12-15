{lib}: {
  repeatRate = lib.mkOption {
    type = lib.types.ints.between 0 200;
    default = 50;
    description = "Key repeats per second on the log-on screen. Zero disables repeat.";
  };
  repeatDelay = lib.mkOption {
    type = lib.types.ints.between 0 2000;
    default = 200;
    description = "Milliseconds before a held key first repeats on the log-on screen.";
  };
}
