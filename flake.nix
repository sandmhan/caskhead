{
  description = "Caskhead local cellar manager";
  inputs = {
    crane.url = "github:ipetkov/crane";
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    # 26.11 removed Intel Mac support. Keep only that target on the last supported series.
    intelMac.url = "github:NixOS/nixpkgs/nixpkgs-26.05-darwin";
  };

  outputs =
    {
      self,
      crane,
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
        pkgs: system:
        let
          craneLib = crane.mkLib pkgs;
          common = {
            pname = manifest.name;
            inherit (manifest) version;
            cargoExtraArgs = "--locked";
            # ADR 0002 requires the bundled SQLite engine in both builds.
            postConfigure = "unset LIBSQLITE3_SYS_USE_PKG_CONFIG";
          };
          cargoArtifacts = craneLib.buildDepsOnly (
            common
            // {
              # Crane generates dummy targets from just the manifest and lockfile.
              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./Cargo.toml
                  ./Cargo.lock
                ];
              };
              buildPhaseCargoCommand = "cargoWithProfile build --locked";
            }
          );
          packageArgs = common // {
            inherit cargoArtifacts;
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
            # Leave the installed binary alone. Keep all tests, but limit optimization
            # and strip symbols from the many temporary integration-test executables.
            cargoTestExtraArgs = ''
              --config profile.release.package.caskhead.opt-level=1 --config 'profile.release.package.caskhead.strip="symbols"'
            '';
            meta = {
              license = lib.licenses.mit;
              mainProgram = manifest.name;
              platforms = systems;
            };
          };
          ownerUiArgs =
            packageArgs
            // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
              CASKHEAD_DESKTOP_HELPER = import ./desktop/helper.nix {
                inherit pkgs;
                script = ./desktop/linux.py;
              };
            }
            // {
              nativeBuildInputs = [ pkgs.nodejs_24 ];
              postPatch = ''
                cp ${./build.rs} build.rs
                mkdir -p frontend
                cp -r ${./frontend/owner} frontend/owner
              '';
              cargoExtraArgs = "${common.cargoExtraArgs} --features owner-ui";
            };
        in
        {
          inherit cargoArtifacts;
          owner-ui = craneLib.buildPackage ownerUiArgs;
          owner-ui-ocr = craneLib.buildPackage (
            ownerUiArgs
            // {
              cargoExtraArgs = "${common.cargoExtraArgs} --features owner-ui,ocr";
            }
          );
          default = craneLib.buildPackage (
            packageArgs
            // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
              CASKHEAD_DESKTOP_HELPER = import ./desktop/helper.nix {
                inherit pkgs;
                script = ./desktop/linux.py;
              };
            }
          );
          # nix build .#ocr: compile and run the OCR tests; no engine or model is bundled.
          ocr = craneLib.buildPackage (
            packageArgs
            // {
              cargoExtraArgs = "${common.cargoExtraArgs} --features ocr";
              # Verify the installed binary exposes opt-in flags without starting a server.
              doInstallCheck = true;
              installCheckPhase = ''
                runHook preInstallCheck
                help=$("$out/bin/${manifest.name}" serve --help)
                grep -Fq -- '--tesseract <PATH>' <<< "$help"
                grep -Fq -- '--tessdata <PATH>' <<< "$help"
                runHook postInstallCheck
              '';
            }
            // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
              CASKHEAD_DESKTOP_HELPER = import ./desktop/helper.nix {
                inherit pkgs;
                script = ./desktop/linux.py;
              };
            }
          );
        }
        // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          desktop =
            let
              launcher = pkgs.writeShellScriptBin "caskhead-desktop" ''
                exec ${lib.getExe self.packages.${system}.ocr} desktop "$@"
              '';
              shortcut = pkgs.makeDesktopItem {
                name = "caskhead";
                desktopName = "Caskhead";
                comment = "Open your local cellar";
                exec = "${launcher}/bin/caskhead-desktop";
                categories = [ "Office" ];
                terminal = false;
              };
            in
            pkgs.symlinkJoin {
              name = "caskhead-desktop-${manifest.version}";
              paths = [
                launcher
                shortcut
              ];
              meta.mainProgram = "caskhead-desktop";
            };
          demo =
            let
              fixtures = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./fixtures/demo/generate.py
                  ./fixtures/demo/artwork
                ];
              };
              cli = lib.getExe self.packages.${system}.ocr;
            in
            pkgs.writeShellApplication {
              name = "caskhead-demo";
              runtimeInputs = [ pkgs.coreutils ];
              text = ''
                if [ "$#" -ne 0 ]; then
                  printf 'Usage: caskhead-demo (no arguments; opens a new synthetic cellar)\n' >&2
                  exit 2
                fi
                umask 077
                demo_dir=$(mktemp -d "''${TMPDIR:-/tmp}/caskhead-demo.XXXXXXXX")
                printf 'Synthetic demo directory: %s\n' "$demo_dir"
                ${lib.getExe pkgs.python3} ${fixtures}/fixtures/demo/generate.py ${cli} "$demo_dir/demo.zip"
                ${cli} restore "$demo_dir/demo.zip" --to-new "$demo_dir/collection" --yes
                exec ${lib.getExe self.packages.${system}.desktop} --data-dir "$demo_dir/collection"
              '';
            };
        }
        // lib.optionalAttrs pkgs.stdenv.hostPlatform.isDarwin {
          owner-ui-desktop = import ./desktop/darwin.nix {
            inherit pkgs craneLib;
            packageArgs = ownerUiArgs;
          };
          desktop = import ./desktop/darwin.nix {
            inherit pkgs craneLib packageArgs;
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
            # Keep local checks and read-only CI jobs on the same toolchain.
            packages =
              with pkgs;
              [
                cargo
                rustc
                rustfmt
                clippy
                sqlite
                curl
                nixfmt
                bashInteractive
                git
                jq
                nodejs
                python3
                shellcheck
                docker-client
                docker-compose
                docker-buildx
              ]
              ++ lib.optionals stdenv.hostPlatform.isLinux [
                # Private network and bind-mount smoke tests.
                iproute2
                util-linuxMinimal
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
                # Policy tests do not stand in for a graphical launch on a real desktop.
                ${lib.getExe pkgs.python3} -B ${./desktop}/test_linux.py Policy PageZoom CatalogPrint ExportChooser
                test -s ${self.packages.${system}.desktop}/share/applications/caskhead.desktop
                ${lib.getExe self.packages.${system}.desktop} --help | grep -Fq 'caskhead desktop'
                timeout 45s bash ${./tests/package-smoke.sh} ${lib.getExe self.packages.${system}.default}
                timeout 45s bash ${./tests/ocr-package-smoke.sh} default ${
                  lib.getExe self.packages.${system}.default
                }
                touch "$out"
              '';
          ocr-offline = pkgs.runCommand "caskhead-ocr-offline" { } ''
            timeout 45s bash ${./tests/ocr-package-smoke.sh} ocr ${lib.getExe self.packages.${system}.ocr}
            touch "$out"
          '';
        }
      );
    };
}
