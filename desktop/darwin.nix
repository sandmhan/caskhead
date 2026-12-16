{
  pkgs,
  craneLib,
  packageArgs,
}:
let
  inherit (pkgs) lib;
  inherit (packageArgs) version;
  helper = pkgs.stdenv.mkDerivation {
    pname = "caskhead-window";
    inherit version;
    src = ./macos;
    buildInputs = [
      pkgs.apple-sdk_14
      (pkgs.darwinMinVersionHook "14.0")
    ];
    buildPhase = ''
      runHook preBuild
      $CC -std=gnu11 -Wall -Wextra -c policy.c
      $CC -std=gnu11 -fobjc-arc -fblocks -Wall -Wextra -Wno-unused-parameter \
        -Werror=unguarded-availability viewer.m proxy.m policy.o \
        -framework AppKit -framework WebKit -framework Network -framework Foundation \
        -o caskhead-window
      runHook postBuild
    '';
    doCheck = true;
    checkPhase = ''
      runHook preCheck
      $CC -std=gnu11 -UNDEBUG test_policy.c policy.o -o test-policy
      ./test-policy
      runHook postCheck
    '';
    installPhase = ''
      runHook preInstall
      install -Dm755 caskhead-window "$out/bin/caskhead-window"
      runHook postInstall
    '';
    meta.mainProgram = "caskhead-window";
  };
  # Keep the CLI and OCR packages independent of the macOS 14 viewer.
  app = craneLib.buildPackage (packageArgs // { CASKHEAD_DESKTOP_HELPER = lib.getExe helper; });
  launcher = pkgs.writeShellScript "caskhead-desktop" ''
    exec ${lib.getExe app} desktop "$@"
  '';
  info = pkgs.writeText "Info.plist" (
    lib.generators.toPlist { escape = true; } {
      CFBundleExecutable = "Caskhead";
      CFBundleIdentifier = "org.caskhead.desktop";
      CFBundleName = "Caskhead";
      CFBundlePackageType = "APPL";
      CFBundleShortVersionString = version;
      CFBundleVersion = version;
      LSMinimumSystemVersion = "14.0";
    }
  );
in
pkgs.runCommand "caskhead-desktop-${version}"
  {
    passthru = { inherit helper; };
    meta.mainProgram = "caskhead-desktop";
  }
  ''
    contents="$out/Applications/Caskhead.app/Contents"
    mkdir -p "$contents/MacOS" "$out/bin"
    install -m644 ${info} "$contents/Info.plist"
    install -m755 ${launcher} "$contents/MacOS/Caskhead"
    ln -s ${launcher} "$out/bin/caskhead-desktop"
    "$out/bin/caskhead-desktop" --help | grep -Fq 'caskhead desktop'
  ''
