{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.appa;
in
{
  options.programs.appa = {
    enable = lib.mkEnableOption "Appa local voice dictation";
    package = lib.mkOption {
      type = lib.types.package;
      description = "Appa package to install.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = lib.elem pkgs.stdenv.hostPlatform.system [
          "x86_64-linux"
          "aarch64-linux"
        ];
        message = "The Appa Nix package supports x86_64-linux and aarch64-linux only.";
      }
    ];
    environment.systemPackages = [ cfg.package ];
  };
}
