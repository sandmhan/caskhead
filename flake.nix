{
  description = "Caskhead local cellar manager";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  # 26.11 removed Intel Mac support. Keep only that target on the last supported series.
  inputs.intelMac.url = "github:NixOS/nixpkgs/nixpkgs-26.05-darwin";

  outputs =
    {
      self,
      nixpkgs,
      intelMac,
    }:
    let
      inherit (nixpkgs) lib;
      linux = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      systems = linux ++ [
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      pkgsFor =
        system: (if system == "x86_64-darwin" then intelMac else nixpkgs).legacyPackages.${system};
      forSystems = systemsList: f: lib.genAttrs systemsList (system: f (pkgsFor system) system);
      manifest = (lib.importTOML ./Cargo.toml).package;
    in
    {
      packages = forSystems systems (
        pkgs: _: {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = manifest.name;
            inherit (manifest) version;
            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./src
                ./migrations
                ./tests
                ./fixtures
                ./LICENSE
              ];
            };
            cargoLock.lockFile = ./Cargo.lock;
            # Undo only nixpkgs' SQLite override: keep ADR 0002's bundled engine.
            postConfigure = "unset LIBSQLITE3_SYS_USE_PKG_CONFIG";
            meta = {
              license = lib.licenses.mit;
              mainProgram = manifest.name;
              platforms = systems;
            };
          };
        }
      );

      apps = lib.genAttrs systems (system: {
        default = {
          type = "app";
          program = lib.getExe self.packages.${system}.default;
          meta.description = "Run Caskhead";
        };
      });

      devShells = forSystems systems (
        pkgs: _: {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              rustfmt
              clippy
              sqlite
              curl
              nixfmt
            ];
          };
        }
      );

      checks = forSystems linux (
        pkgs: system: {
          offline =
            pkgs.runCommand "caskhead-offline"
              {
                nativeBuildInputs = [
                  pkgs.curl
                  pkgs.sqlite
                ];
              }
              ''
                timeout 45s bash ${./tests/package-smoke.sh} ${lib.getExe self.packages.${system}.default}
                touch "$out"
              '';
        }
      );
    };
}
