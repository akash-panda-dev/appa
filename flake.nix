{
  description = "Appa local-first voice dictation";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self, nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      package = pkgs: self.packages.${pkgs.stdenv.hostPlatform.system}.appa;
    in
    {
      packages = forSystems (
        pkgs:
        let
          appa = pkgs.callPackage ./nix/package.nix { };
        in
        {
          inherit appa;
          default = appa;
        }
      );

      overlays.default = final: _prev: {
        appa = final.callPackage ./nix/package.nix { };
      };

      nixosModules.appa =
        { pkgs, ... }:
        {
          imports = [ ./nix/module.nix ];
          programs.appa.package = nixpkgs.lib.mkDefault (package pkgs);
        };
      nixosModules.default = self.nixosModules.appa;

      homeManagerModules.appa =
        { pkgs, ... }:
        {
          imports = [ ./nix/hm-module.nix ];
          programs.appa.package = nixpkgs.lib.mkDefault (package pkgs);
        };
      homeManagerModules.default = self.homeManagerModules.appa;

      devShells = forSystems (pkgs: {
        default = (package pkgs).devShell;
      });
      checks = forSystems (pkgs: import ./nix/checks.nix { inherit self pkgs; });
      formatter = forSystems (pkgs: pkgs.nixfmt);
    };
}
