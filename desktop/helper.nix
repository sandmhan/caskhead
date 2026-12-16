# Private Linux window process. Keep both the script and its imports in the
# locked store, independent of the working directory and user Python packages.
{ pkgs, script }:
let
  inherit (pkgs) lib python3 gsettings-desktop-schemas;
  typelibs = lib.makeSearchPathOutput "lib" "lib/girepository-1.0" (
    with pkgs;
    [
      glib
      gobject-introspection-unwrapped
      gdk-pixbuf
      at-spi2-core
      harfbuzz
      pango
      gtk3
      libsoup_3
      webkitgtk_4_1
    ]
  );
  bootstrap = pkgs.writeText "caskhead-window.py" ''
    import runpy, sys
    sys.path.insert(0, "${pkgs.python3Packages.pygobject3}/${python3.sitePackages}")
    runpy.run_path("${script}", run_name="__main__")
  '';
in
pkgs.writeShellScript "caskhead-window" ''
  export GI_TYPELIB_PATH=${typelibs}
  export XDG_DATA_DIRS=${gsettings-desktop-schemas}/share/gsettings-schemas/${gsettings-desktop-schemas.name}:''${XDG_DATA_DIRS:-/usr/local/share:/usr/share}
  exec ${lib.getExe python3} -I -B ${bootstrap}
''
